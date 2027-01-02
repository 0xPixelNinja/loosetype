//! A local server, a key made for the run and the real signing and updating tools.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::process::Command;
use std::sync::Mutex;

use serde_json::json;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};

use super::*;

const INSTALLER: &str = "Loosetype_9.9.9_x64-setup.exe";
const MAC: &str = "Loosetype_9.9.9_aarch64.app.tar.gz";

type Files = Arc<Mutex<HashMap<String, Vec<u8>>>>;

fn serve(files: Files) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(&stream).lines().map(|line| line.unwrap());
            let path = lines.next().unwrap().split(' ').nth(1).unwrap().to_owned();
            lines.by_ref().find(|line| line.is_empty());
            let files = files.lock().unwrap();
            let (status, body) = match files.get(&path) {
                Some(body) => ("200 OK", body.as_slice()),
                None => ("404 Not Found", &[][..]),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            // The app may hang up early.
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    address
}

fn node(arguments: &[&str]) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new("node")
        .current_dir(root)
        .args(arguments)
        .env_remove("TAURI_SIGNING_PRIVATE_KEY")
        .env_remove("TAURI_SIGNING_PRIVATE_KEY_PATH")
        .env_remove("TAURI_SIGNING_PRIVATE_KEY_PASSWORD")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

const TAURI: &str = "app/node_modules/@tauri-apps/cli/tauri.js";

/// A key pair made for one test: the file with the private key, and the public key.
fn key(folder: &Path, name: &str) -> (String, String) {
    let private = folder.join(name).to_str().unwrap().to_owned();
    node(&[
        TAURI, "signer", "generate", "--ci", "-p", "test", "-w", &private,
    ]);
    let public = fs::read_to_string(format!("{private}.pub")).unwrap();
    (private, public.trim().to_owned())
}

/// A release as the release workflow makes it, served to an app that trusts `public`.
struct Rig {
    folder: tempfile::TempDir,
    private: String,
    public: String,
    files: Files,
    address: String,
}

impl Rig {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let (private, public) = key(folder.path(), "ours");
        let files = Files::default();
        let address = serve(Arc::clone(&files));
        Self {
            folder,
            private,
            public,
            files,
            address,
        }
    }

    fn publish(&self, signed_as: &str, announced: &str, private: &str) {
        let release = self.folder.path().join("release");
        let _ = fs::remove_dir_all(&release);
        fs::create_dir_all(&release).unwrap();
        for name in [INSTALLER, MAC] {
            let file = release.join(name);
            fs::write(&file, b"a newer Loosetype").unwrap();
            node(&[
                TAURI,
                "signer",
                "sign",
                "-f",
                private,
                "-p",
                "test",
                "--app-version",
                signed_as,
                file.to_str().unwrap(),
            ]);
        }
        // The list names the key pair of the signatures, so it is made with the signer's own key.
        let conf = self.folder.path().join("tauri.conf.json");
        let public = fs::read_to_string(format!("{private}.pub")).unwrap();
        let updater = json!({ "plugins": { "updater": { "pubkey": public.trim() } } });
        fs::write(&conf, updater.to_string()).unwrap();
        node(&[
            "tools/installer/latest.mjs",
            release.to_str().unwrap(),
            announced,
            &self.address,
            conf.to_str().unwrap(),
        ]);
        let mut files = self.files.lock().unwrap();
        for name in [INSTALLER, "latest.json"] {
            files.insert(format!("/{name}"), fs::read(release.join(name)).unwrap());
        }
    }

    fn app(&self, public: &str) -> tauri::App<MockRuntime> {
        let mut context = mock_context(noop_assets());
        let updater = json!({
            "pubkey": public,
            "endpoints": [format!("{}/latest.json", self.address)],
            "requireSignedVersion": true,
        });
        context
            .config_mut()
            .plugins
            .0
            .insert("updater".into(), updater);
        let plugin = tauri_plugin_updater::Builder::new().target("windows-x86_64");
        mock_builder()
            .plugin(plugin.build())
            .build(context)
            .unwrap()
    }

    fn stored(&self) -> PathBuf {
        self.folder.path().join("update")
    }

    fn releases(&self, app: &tauri::App<MockRuntime>) -> Arc<dyn Releases> {
        configured(app.handle(), &self.stored()).unwrap()
    }

    fn check(&self) -> Result<Option<Box<dyn Release>>> {
        self.releases(&self.app(&self.public)).check()
    }

    fn found(&self) -> Box<dyn Release> {
        self.check().unwrap().unwrap()
    }

    fn refused(&self) {
        let mut release = self.found();
        let error = release.download(&mut |_| {}).unwrap_err();
        assert_eq!(error.code, ErrorCode::DownloadFailed);
        assert!(!self.stored().join("update.bin").exists());
    }
}

#[test]
fn a_signed_newer_version_is_downloaded_and_checked_again_before_installing() {
    let rig = Rig::new();
    rig.publish("9.9.9", "9.9.9", &rig.private);
    let mut release = rig.found();
    assert_eq!(release.version(), "9.9.9");
    let mut percent = Vec::new();
    release.download(&mut |done| percent.push(done)).unwrap();
    assert_eq!(percent.last(), Some(&100));
    let file = rig.stored().join("update.bin");
    assert_eq!(fs::read(&file).unwrap(), b"a newer Loosetype");

    fs::write(&file, b"something else").unwrap();
    assert!(release.install(false).is_err());
}

#[test]
fn a_file_signed_with_another_key_is_refused() {
    let rig = Rig::new();
    let (other, _) = key(rig.folder.path(), "other");
    rig.publish("9.9.9", "9.9.9", &other);
    rig.refused();
}

#[test]
fn a_changed_file_is_refused() {
    let rig = Rig::new();
    rig.publish("9.9.9", "9.9.9", &rig.private);
    let changed = b"a newer Loosetypf".to_vec();
    rig.files
        .lock()
        .unwrap()
        .insert(format!("/{INSTALLER}"), changed);
    rig.refused();
}

#[test]
fn an_older_version_is_not_taken_even_under_a_newer_number() {
    let rig = Rig::new();
    rig.publish("0.0.1", "0.0.1", &rig.private);
    assert!(rig.check().unwrap().is_none());
    rig.publish("0.0.1", "9.9.9", &rig.private);
    rig.refused();
}

#[test]
fn a_missing_list_is_no_news_and_no_connection_is_offline() {
    let mut rig = Rig::new();
    assert!(rig.check().unwrap().is_none());
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    rig.address = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    assert_eq!(rig.check().err().unwrap().code, ErrorCode::Offline);
}

#[test]
fn without_a_public_key_there_is_no_updating() {
    let rig = Rig::new();
    assert!(configured(rig.app("").handle(), &rig.stored()).is_none());
}
