//! Installing an agent from a server on this machine.
#![cfg(target_os = "linux")]

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use flate2::{Compression, write::GzEncoder};
use overworld_agent::install::{Package, Release, ensure};
use sha2::{Digest, Sha256};

struct Server {
    url: String,
    sha256: String,
    requests: Arc<AtomicUsize>,
}

impl Server {
    fn package(&self) -> Package<'_> {
        Package {
            folder: "adapter",
            version: "v1",
            executables: &BOTH,
            release: Some(Release {
                url: &self.url,
                sha256: &self.sha256,
            }),
        }
    }
}

fn archive(names: &[&str]) -> Vec<u8> {
    // Does not compress, so that the download comes in several pieces.
    let mut noise = 1_u32;
    let content: Vec<u8> = std::iter::repeat_with(|| {
        noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (noise >> 24) as u8
    })
    .take(600_000)
    .collect();
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for name in names {
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o755);
        tar.append_data(&mut header, name, content.as_slice())
            .unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

/// Announces the whole size, and sends only the first `sent` bytes.
fn serve(body: Vec<u8>, sent: usize) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/adapter.tar.gz", listener.local_addr().unwrap());
    let sha256 = Sha256::digest(&body)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let requests = Arc::new(AtomicUsize::new(0));
    let counter = requests.clone();
    std::thread::spawn(move || {
        for connection in listener.incoming() {
            let mut connection = connection.unwrap();
            counter.fetch_add(1, Ordering::SeqCst);
            let mut request = BufReader::new(connection.try_clone().unwrap()).lines();
            while !request.next().unwrap().unwrap().is_empty() {}
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            connection.write_all(head.as_bytes()).unwrap();
            connection.write_all(&body[..sent]).unwrap();
        }
    });
    Server {
        url,
        sha256,
        requests,
    }
}

fn complete(names: &[&str]) -> Server {
    let body = archive(names);
    let size = body.len();
    serve(body, size)
}

const BOTH: [&str; 2] = ["agent-acp", "agent"];

#[test]
fn installs_once_and_tells_the_progress() {
    let data = tempfile::tempdir().unwrap();
    let server = complete(&BOTH);
    let progress = RefCell::new(Vec::new());
    let install = || {
        ensure(data.path(), &server.package(), |percent| {
            progress.borrow_mut().push(percent)
        })
    };

    let folder = install().unwrap();
    assert!(BOTH.iter().all(|name| folder.join(name).is_file()));
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        folder.join("agent").metadata().unwrap().permissions().mode() & 0o777,
        0o755
    );
    let seen = progress.take();
    assert!(seen.len() > 3 && seen.is_sorted(), "{seen:?}");
    assert_eq!((seen.first(), seen.last()), (Some(&0), Some(&100)));

    assert_eq!(install().unwrap(), folder);
    assert_eq!(server.requests.load(Ordering::SeqCst), 1);
    assert!(progress.take().is_empty());
    let left = std::fs::read_dir(data.path().join("adapter"))
        .unwrap()
        .count();
    assert_eq!(left, 1, "only the installed version remains");
}

#[test]
fn refuses_what_is_not_the_pinned_archive() {
    let data = tempfile::tempdir().unwrap();
    let mut server = complete(&BOTH);
    server.sha256 = "0".repeat(64);
    let error = ensure(data.path(), &server.package(), |_| ())
        .unwrap_err()
        .to_string();
    assert!(error.contains("damaged"), "{error}");
    assert_eq!(
        std::fs::read_dir(data.path().join("adapter"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn recovers_from_an_interrupted_install() {
    let data = tempfile::tempdir().unwrap();
    let body = archive(&BOTH);
    let half = body.len() / 2;
    assert!(ensure(data.path(), &serve(body, half).package(), |_| ()).is_err());

    // The IDE was closed while extracting, and an older bug left half an install.
    let adapter = data.path().join("adapter");
    for folder in ["v1.new", "v1"] {
        std::fs::create_dir_all(adapter.join(folder)).unwrap();
        std::fs::write(adapter.join(folder).join("agent"), "metade").unwrap();
    }
    let installed = ensure(data.path(), &complete(&BOTH).package(), |_| ()).unwrap();
    assert_eq!(installed.join("agent").metadata().unwrap().len(), 600_000);
    assert_eq!(std::fs::read_dir(&adapter).unwrap().count(), 1);
}

#[test]
fn refuses_an_archive_without_the_cli() {
    let data = tempfile::tempdir().unwrap();
    let server = complete(&["agent-acp"]);
    let error = ensure(data.path(), &server.package(), |_| ()).unwrap_err();
    assert!(
        format!("{error:#}").contains("came without `agent`"),
        "{error:#}"
    );
    assert_eq!(
        std::fs::read_dir(data.path().join("adapter"))
            .unwrap()
            .count(),
        0
    );
}
