//! Every way a download can go wrong.

#![allow(clippy::unwrap_used)]

mod support;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use loosetype_contracts::*;
use loosetype_packs::Options;
use loosetype_testkit::ServerFault;
use support::*;

/// The speech pack comes after its helper, so the first request is for the helper.
fn world() -> (World, List) {
    let world = World::new();
    let list = world.list(&[vad(), small("1", 2)]);
    (world, list)
}

/// Answers one request with `body`, sent in small pieces with a pause before each.
fn steady_server(body: Vec<u8>, pieces: usize, pause: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/file", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = BufReader::new(stream.try_clone().unwrap()).lines();
        while !request.next().unwrap().unwrap().is_empty() {}
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
            body.len()
        )
        .unwrap();
        for piece in body.chunks(body.len().div_ceil(pieces)) {
            std::thread::sleep(pause);
            stream.write_all(piece).unwrap();
        }
    });
    url
}

#[test]
fn a_slow_download_that_keeps_moving_outlasts_every_limit() {
    let (world, mut list) = world();
    let file = &mut list.manifest.packs[0].files[0];
    let body = vad().files.remove(0).download;
    file.urls = vec![steady_server(body, 30, Duration::from_millis(100))];
    // The longest limit on a request is twice this.
    let packs = world.open(&list);
    let began = Instant::now();

    assert_eq!(install(&packs, "vad"), done());
    assert!(began.elapsed() >= Duration::from_secs(3));
}

#[test]
fn installs_a_pack_with_its_helper() {
    let (world, list) = world();
    let packs = world.open(&list);
    let id = PackId::from("small");
    assert_eq!(packs.status(&id).unwrap(), PackStatus::Available);

    let (sender, receiver) = unbounded();
    packs.install(&id, sender).unwrap();
    let seen = wait(&receiver);

    assert_eq!(seen.first(), Some(&PackStatus::Waiting));
    assert!(seen.contains(&PackStatus::Checking));
    assert_eq!(seen.last(), Some(&done()));
    let total: u64 = list.manifest.packs.iter().map(Pack::download_bytes).sum();
    assert!(seen.contains(&PackStatus::Downloading {
        done_bytes: total,
        total_bytes: total
    }));

    let ready = packs
        .resolve(&language("uk"), &ModelChoice::Automatic)
        .unwrap();
    let roles: Vec<&str> = ready.files.iter().map(|f| f.role.as_str()).collect();
    assert_eq!(roles, ["model.bin", "vad.onnx"]);
    assert_eq!(
        std::fs::read(&ready.files[0].path).unwrap(),
        bytes(2, 300_000)
    );
    assert!(!world.root().join("downloads/small").exists());
}

#[test]
fn goes_on_after_a_cut_connection() {
    let (world, list) = world();
    let packs = world.open(&list);
    world.server.then(ServerFault::CutAfter(10_000));

    let stopped = install(&packs, "small");
    assert_eq!(code(&stopped), ErrorCode::DownloadFailed);
    assert!(matches!(stopped, PackStatus::Stopped { percent, .. } if percent > 0));
    assert_eq!(packs.status(&"small".into()).unwrap(), stopped);
    assert!(
        packs
            .resolve(&language("en"), &ModelChoice::Automatic)
            .is_err()
    );

    assert_eq!(install(&packs, "small"), done());
    assert_eq!(world.server.ranges()[1], Some(10_000));
}

#[test]
fn starts_over_when_the_server_ignores_the_range() {
    let (world, list) = world();
    let packs = world.open(&list);
    world.server.then(ServerFault::CutAfter(10_000));
    install(&packs, "small");

    world.server.then(ServerFault::IgnoreRange);
    assert_eq!(install(&packs, "small"), done());
    assert_eq!(world.server.ranges()[1], Some(10_000));
}

#[test]
fn tries_the_next_address() {
    let (world, mut list) = world();
    let urls = &mut list.manifest.packs[0].files[0].urls;
    urls.insert(0, format!("{}.gone", urls[0]));
    urls.push(urls[1].clone());
    let packs = world.open(&list);
    // The first address is missing, the second sends a changed byte, the third is fine.
    world.server.then(ServerFault::Status(404));
    world.server.then(ServerFault::Corrupt);

    assert_eq!(install(&packs, "vad"), done());
    assert_eq!(world.server.ranges(), [None, None, None]);
}

#[test]
fn keeps_nothing_of_a_changed_file() {
    let (world, list) = world();
    let packs = world.open(&list);
    world.server.then(ServerFault::Corrupt);

    assert_eq!(code(&install(&packs, "small")), ErrorCode::HashMismatch);
    assert_eq!(
        std::fs::read_dir(world.root().join("downloads/small"))
            .unwrap()
            .count(),
        0
    );
    assert_eq!(install(&packs, "small"), done());
}

#[test]
fn refuses_a_file_of_the_wrong_size() {
    let (world, list) = world();
    let url = &list.manifest.packs[0].files[0].urls[0];
    let path = &url[url.find("/vad/").unwrap()..];
    let packs = world.open(&list);
    for served in [bytes(9, 500_000), bytes(9, 500)] {
        world.server.serve(path, served);
        assert_eq!(code(&install(&packs, "vad")), ErrorCode::HashMismatch);
        assert_eq!(
            std::fs::read_dir(world.root().join("downloads/vad"))
                .unwrap()
                .count(),
            0
        );
    }
}

#[test]
fn stops_unpacking_at_the_listed_size() {
    let (world, mut list) = world();
    list.manifest.packs[0].files[0].installed.bytes = 1000;
    let packs = world.open(&list);

    assert_eq!(code(&install(&packs, "vad")), ErrorCode::HashMismatch);
    assert!(!world.root().join("installed/vad").exists());
}

#[test]
fn stops_when_nothing_arrives_and_resumes() {
    let (world, list) = world();
    let packs = world.open(&list);
    world.server.then(ServerFault::StallAfter(70_000));

    assert_eq!(code(&install(&packs, "vad")), ErrorCode::DownloadStalled);
    assert_eq!(install(&packs, "vad"), done());
    assert!(world.server.ranges()[1].is_some_and(|from| from > 0));
}

#[test]
fn does_not_start_on_a_full_disk() {
    let (world, list) = world();
    let packs = world.open_with(
        &list,
        Options {
            free_bytes: |_| Some(1000),
            ..options()
        },
    );

    assert_eq!(code(&install(&packs, "small")), ErrorCode::DiskFull);
    assert!(world.server.ranges().is_empty());
}

#[test]
fn says_offline_when_no_server_answers() {
    let (world, mut list) = world();
    // Nothing listens on the port of a server that was closed.
    let closed = loosetype_testkit::PackServer::start().serve("/vad", Vec::new());
    list.manifest.packs[0].files[0].urls = vec![closed];
    // Windows takes a few seconds to give up on a closed port.
    let packs = world.open_with(
        &list,
        Options {
            stall_limit: Duration::from_secs(30),
            ..options()
        },
    );
    std::thread::sleep(Duration::from_millis(100));

    assert_eq!(code(&install(&packs, "vad")), ErrorCode::Offline);
    assert_eq!(packs.catalog().len(), 2);
}

#[test]
fn cancels_a_silent_download_at_once_and_keeps_the_part() {
    let (world, list) = world();
    let packs = world.open_with(
        &list,
        Options {
            stall_limit: Duration::from_secs(30),
            ..options()
        },
    );
    let id = PackId::from("vad");
    world.server.then(ServerFault::StallAfter(70_000));
    let (sender, receiver) = unbounded();
    packs.install(&id, sender).unwrap();
    let (queued, waiting) = unbounded();
    packs.install(&"small".into(), queued).unwrap();
    while !matches!(
        receiver.recv_timeout(Duration::from_secs(5)).unwrap().status,
        PackStatus::Downloading { done_bytes, .. } if done_bytes > 0
    ) {}

    packs.cancel(&"small".into()).unwrap();
    assert_eq!(code(&wait(&waiting).pop().unwrap()), ErrorCode::Cancelled);
    let began = Instant::now();
    packs.cancel(&id).unwrap();
    // Asked for again before the cancelled job is gone.
    let (again, retried) = unbounded();
    packs.install(&id, again).unwrap();
    assert_eq!(code(&wait(&receiver).pop().unwrap()), ErrorCode::Cancelled);
    assert!(began.elapsed() < Duration::from_secs(2));

    assert_eq!(wait(&retried).pop(), Some(done()));
    assert!(world.server.ranges()[1].is_some_and(|from| from > 0));
}

#[test]
fn goes_on_after_the_app_restarts_during_a_download() {
    let (world, list) = world();
    let patient = || Options {
        stall_limit: Duration::from_secs(30),
        ..options()
    };
    let packs = world.open_with(&list, patient());
    world.server.then(ServerFault::StallAfter(70_000));
    let (sender, receiver) = unbounded();
    packs.install(&"vad".into(), sender).unwrap();
    while !matches!(
        receiver.recv_timeout(Duration::from_secs(5)).unwrap().status,
        PackStatus::Downloading { done_bytes, .. } if done_bytes > 0
    ) {}
    drop(packs);

    let packs = world.open(&list);
    let status = packs.status(&"vad".into()).unwrap();
    assert!(matches!(status, PackStatus::Stopped { percent, .. } if percent > 0));
    assert_eq!(install(&packs, "vad"), done());
    assert!(world.server.ranges()[1].is_some_and(|from| from > 0));
}

/// With pauses short enough to see the next try.
fn eager() -> Options {
    Options {
        retry_pauses: vec![Duration::from_millis(50)],
        ..options()
    }
}

/// Long enough for several tries with those pauses.
fn settle() {
    std::thread::sleep(Duration::from_millis(500));
}

#[test]
fn a_cut_download_goes_on_by_itself_from_where_it_stopped() {
    let (world, list) = world();
    let packs = world.open_with(&list, eager());
    world.server.then(ServerFault::CutAfter(1_000));

    let (sender, receiver) = unbounded();
    packs.install(&"vad".into(), sender).unwrap();

    let stopped = wait(&receiver).pop().unwrap();
    assert!(matches!(
        stopped,
        PackStatus::Stopped { retrying: true, .. }
    ));
    assert_eq!(wait(&receiver).pop(), Some(done()));
    assert_eq!(world.server.ranges(), [None, Some(1_000)]);
}

#[test]
fn keeps_trying_until_the_server_answers_again() {
    let (world, list) = world();
    let packs = world.open_with(&list, eager());
    for _ in 0..4 {
        world.server.then(ServerFault::Status(503));
    }

    let (sender, receiver) = unbounded();
    packs.install(&"vad".into(), sender).unwrap();

    for _ in 0..4 {
        assert_eq!(
            code(&wait(&receiver).pop().unwrap()),
            ErrorCode::DownloadFailed
        );
    }
    assert_eq!(wait(&receiver).pop(), Some(done()));
    assert_eq!(world.server.ranges().len(), 5);
}

#[test]
fn pauses_between_the_tries() {
    let (world, list) = world();
    let pause = Duration::from_millis(300);
    let packs = world.open_with(
        &list,
        Options {
            retry_pauses: vec![pause],
            ..options()
        },
    );
    world.server.then(ServerFault::Status(503));
    let (sender, receiver) = unbounded();
    packs.install(&"vad".into(), sender).unwrap();
    wait(&receiver);
    let stopped = Instant::now();

    assert_eq!(wait(&receiver).pop(), Some(done()));
    assert!(stopped.elapsed() >= pause - Duration::from_millis(50));
}

/// Leaves a download that the closing app cut off.
fn cut_off_by_closing(world: &World, list: &List) {
    let packs = world.open_with(
        list,
        Options {
            stall_limit: Duration::from_secs(30),
            ..options()
        },
    );
    world.server.then(ServerFault::StallAfter(70_000));
    let (sender, receiver) = unbounded();
    packs.install(&"vad".into(), sender).unwrap();
    while !matches!(
        receiver.recv_timeout(Duration::from_secs(5)).unwrap().status,
        PackStatus::Downloading { done_bytes, .. } if done_bytes > 0
    ) {}
}

#[test]
fn goes_on_by_itself_after_the_app_was_closed() {
    let (world, list) = world();
    cut_off_by_closing(&world, &list);

    let packs = world.open(&list);
    let (sender, receiver) = unbounded();
    packs.resume(sender).unwrap();

    assert_eq!(wait(&receiver).pop(), Some(done()));
    assert!(world.server.ranges()[1].is_some_and(|from| from > 0));
    assert!(packs.installed(&"vad".into()).is_some());
}

#[test]
fn one_that_waited_for_its_next_try_goes_on_after_a_restart_too() {
    let (world, list) = world();
    let packs = world.open(&list);
    world.server.then(ServerFault::CutAfter(1_000));
    install(&packs, "vad");
    drop(packs);

    let packs = world.open(&list);
    let (sender, receiver) = unbounded();
    packs.resume(sender).unwrap();

    assert_eq!(wait(&receiver).pop(), Some(done()));
    assert_eq!(world.server.ranges(), [None, Some(1_000)]);
}

#[test]
fn one_the_user_stopped_stays_stopped() {
    let (world, list) = world();
    let id = PackId::from("vad");
    let packs = world.open_with(&list, eager());
    world.server.then(ServerFault::StallAfter(70_000));
    let (sender, receiver) = unbounded();
    packs.install(&id, sender).unwrap();
    while !matches!(
        receiver.recv_timeout(Duration::from_secs(5)).unwrap().status,
        PackStatus::Downloading { done_bytes, .. } if done_bytes > 0
    ) {}
    packs.cancel(&id).unwrap();
    let stopped = wait(&receiver).pop().unwrap();
    assert!(matches!(
        stopped,
        PackStatus::Stopped {
            retrying: false,
            ..
        }
    ));
    drop(packs);

    let packs = world.open_with(&list, eager());
    let (sender, _receiver) = unbounded();
    packs.resume(sender).unwrap();
    settle();
    assert_eq!(world.server.ranges().len(), 1);
}

#[test]
fn stopping_one_that_waits_for_its_next_try_ends_the_tries() {
    let (world, list) = world();
    let id = PackId::from("vad");
    let packs = world.open(&list);
    world.server.then(ServerFault::CutAfter(1_000));
    let (sender, receiver) = unbounded();
    packs.install(&id, sender).unwrap();
    wait(&receiver);

    packs.cancel(&id).unwrap();

    let stopped = wait(&receiver).pop().unwrap();
    assert_eq!(packs.status(&id).unwrap(), stopped);
    assert!(matches!(
        stopped,
        PackStatus::Stopped {
            code: ErrorCode::Cancelled,
            retrying: false,
            ..
        }
    ));
    let (sender, _receiver) = unbounded();
    packs.resume(sender).unwrap();
    settle();
    assert_eq!(world.server.ranges().len(), 1);
}

/// One try, and neither another by itself nor one at the next start.
fn gives_up(world: &World, list: &List, options: fn() -> Options, why: ErrorCode) {
    let packs = world.open_with(list, options());
    let status = install(&packs, "vad");
    assert_eq!(code(&status), why);
    assert!(matches!(
        status,
        PackStatus::Stopped {
            retrying: false,
            ..
        }
    ));
    let asked = world.server.ranges().len();
    settle();
    drop(packs);

    let packs = world.open_with(list, options());
    let (sender, _receiver) = unbounded();
    packs.resume(sender).unwrap();
    settle();
    assert_eq!(world.server.ranges().len(), asked);
}

#[test]
fn a_full_disk_is_not_tried_again() {
    let (world, list) = world();
    let full = || Options {
        free_bytes: |_| Some(1000),
        ..eager()
    };
    gives_up(&world, &list, full, ErrorCode::DiskFull);
}

#[test]
fn a_wrong_file_is_not_tried_again() {
    let (world, list) = world();
    world.server.then(ServerFault::Corrupt);
    gives_up(&world, &list, eager, ErrorCode::HashMismatch);
}
