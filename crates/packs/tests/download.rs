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
