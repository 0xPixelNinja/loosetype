//! Small made-up packs on testkit's server.

// Each test program uses a part of this.
#![allow(dead_code)]

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use flate2::{Compression, write::GzEncoder};
use loosetype_contracts::*;
use loosetype_packs::{Options, Packs};
use loosetype_testkit::PackServer;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

/// Long enough to tell the pieces of a download apart, and it does not compress away.
pub fn bytes(seed: u8, length: usize) -> Vec<u8> {
    let mut state = u32::from(seed) + 1;
    (0..length)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) as u8
        })
        .collect()
}

pub fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = GzEncoder::new(Vec::new(), Compression::default());
    out.write_all(data).unwrap();
    out.finish().unwrap()
}

fn check(data: &[u8]) -> String {
    let hex: String = Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!(r#"{{"bytes":{},"sha256":"{hex}"}}"#, data.len())
}

pub struct File {
    pub name: &'static str,
    pub download: Vec<u8>,
    installed: Vec<u8>,
}

pub fn packed(name: &'static str, seed: u8) -> File {
    let installed = bytes(seed, 300_000);
    File {
        name,
        download: gzip(&installed),
        installed,
    }
}

pub fn plain(name: &'static str, seed: u8) -> File {
    let installed = bytes(seed, 100_000);
    File {
        name,
        download: installed.clone(),
        installed,
    }
}

pub struct TestPack {
    id: &'static str,
    version: &'static str,
    engine: &'static str,
    languages: &'static str,
    requires: &'static str,
    memory_mb: u32,
    pub files: Vec<File>,
}

pub fn vad() -> TestPack {
    TestPack {
        id: "vad",
        version: "1",
        engine: "tinyasr",
        languages: "",
        requires: "",
        memory_mb: 10,
        files: vec![packed("vad.onnx", 1)],
    }
}

pub fn small(version: &'static str, seed: u8) -> TestPack {
    TestPack {
        id: "small",
        version,
        engine: "tinyasr",
        languages: r#""en","uk""#,
        requires: r#""vad""#,
        memory_mb: 200,
        files: vec![packed("model.bin", seed)],
    }
}

pub fn large() -> TestPack {
    TestPack {
        id: "large",
        version: "1",
        engine: "sherpa",
        languages: r#""en","ru""#,
        requires: "",
        memory_mb: 1000,
        files: vec![plain("encoder.bin", 3), plain("tokens.txt", 4)],
    }
}

/// One server, one folder, and lists that point at them.
pub struct World {
    pub server: PackServer,
    pub dir: TempDir,
}

/// A list ready to open: parsed, and as the text kept with installs.
pub struct List {
    pub manifest: PackManifest,
    text: String,
}

impl World {
    pub fn new() -> Self {
        Self {
            server: PackServer::start(),
            dir: tempfile::tempdir().unwrap(),
        }
    }

    pub fn list(&self, packs: &[TestPack]) -> List {
        let mut urls = Vec::new();
        let packs: Vec<String> = packs
            .iter()
            .map(|pack| {
                let files: Vec<String> = pack
                    .files
                    .iter()
                    .map(|file| {
                        let path = format!("/{}/{}/{}", pack.id, pack.version, file.name);
                        urls.push(self.server.serve(&path, file.download.clone()));
                        let compression = if file.download == file.installed {
                            "none"
                        } else {
                            "gzip"
                        };
                        format!(
                            r#"{{"role":"{name}","path":"{name}","urls":["https://example.org{path}"],"compression":"{compression}","download":{},"installed":{}}}"#,
                            check(&file.download),
                            check(&file.installed),
                            name = file.name,
                        )
                    })
                    .collect();
                let kind = if pack.languages.is_empty() { "helper" } else { "speech" };
                format!(
                    r#"{{"id":"{}","version":"{}","kind":"{kind}","engine":"{}","min_engine_version":"0.1.0","languages":[{}],"requires":[{}],"files":[{}],"memory_mb":{},"licence":"MIT","credit":null}}"#,
                    pack.id,
                    pack.version,
                    pack.engine,
                    pack.languages,
                    pack.requires,
                    files.join(","),
                    pack.memory_mb,
                )
            })
            .collect();
        let text = format!(
            r#"{{"schema_version":1,"revision":1,"packs":[{}]}}"#,
            packs.join(",")
        );
        let mut manifest = PackManifest::from_json(&text).unwrap();
        let mut urls = urls.into_iter();
        for file in manifest.packs.iter_mut().flat_map(|p| &mut p.files) {
            file.urls = vec![urls.next().unwrap()];
        }
        List { manifest, text }
    }

    pub fn open(&self, list: &List) -> Packs {
        self.open_with(list, options())
    }

    pub fn open_with(&self, list: &List, options: Options) -> Packs {
        Packs::with_manifest(self.root(), list.manifest.clone(), &list.text, options).unwrap()
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }
}

pub fn options() -> Options {
    Options {
        stall_limit: Duration::from_millis(500),
        // Long enough that a test sees a download stopped, not already tried again.
        retry_pauses: vec![Duration::from_secs(600)],
        ..Options::default()
    }
}

/// Every status up to the one that ends the job.
pub fn wait(progress: &Receiver<PackProgress>) -> Vec<PackStatus> {
    let mut seen = Vec::new();
    loop {
        let status = progress
            .recv_timeout(Duration::from_secs(20))
            .expect("the job did not end")
            .status;
        let end = matches!(
            status,
            PackStatus::Installed { .. } | PackStatus::Stopped { .. }
        );
        seen.push(status);
        if end {
            return seen;
        }
    }
}

/// Installs and returns how it ended.
pub fn install(packs: &Packs, id: &str) -> PackStatus {
    let (sender, receiver) = unbounded();
    packs.install(&id.into(), sender).unwrap();
    wait(&receiver).pop().unwrap()
}

pub fn language(tag: &str) -> Vec<LanguageTag> {
    vec![LanguageTag::parse(tag).unwrap()]
}

pub fn done() -> PackStatus {
    PackStatus::Installed {
        update_available: false,
    }
}

pub fn code(status: &PackStatus) -> ErrorCode {
    match status {
        PackStatus::Stopped { code, .. } => *code,
        other => panic!("not stopped: {other:?}"),
    }
}
