#![cfg(feature = "snes")]

use slot::server::Server;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const AUTH: &str = "c2xvdDoxMjM0";

fn start() -> (tempfile::TempDir, Server) {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(dir.path().to_path_buf(), 0, "1234".to_string()).unwrap();
    (dir, server)
}

fn send(port: u16, raw: &[u8]) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(raw).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).into_owned();
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .unwrap_or_default();
    (status, body)
}

fn upload(port: u16, target: &str, name: &str, data: &[u8]) -> (u16, String) {
    let boundary = "----slotboundary42";
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let mut raw = format!(
        "POST {target} HTTP/1.1\r\nHost: x\r\nAuthorization: Basic {AUTH}\r\nContent-Type: multipart/form-data; boundary={boundary}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(&body);
    send(port, &raw)
}

#[test]
fn a_picture_sent_to_photos_lands_in_the_photos_folder() {
    let (d, server) = start();
    let p = server.port();
    for name in ["IMG_1.jpg", "IMG_2.JPEG", "scan.png"] {
        let (status, body) = upload(p, "/api/photos", name, b"picture bytes");
        assert_eq!(status, 200, "{name} {body}");
        assert_eq!(
            std::fs::read(d.path().join("Photos").join(name)).unwrap(),
            b"picture bytes"
        );
    }
    server.stop();
}

#[test]
fn a_picture_sent_into_a_named_folder_makes_that_album() {
    let (d, server) = start();
    let p = server.port();
    let (status, body) = upload(p, "/api/photos/Trip%20to%20Lisbon", "a.jpg", b"1");
    assert_eq!(status, 200, "{body}");
    assert!(d.path().join("Photos/Trip to Lisbon/a.jpg").exists());
    let (status, body) = upload(p, "/api/fs/card/Photos/Family", "b.png", b"2");
    assert_eq!(status, 200, "{body}");
    assert!(d.path().join("Photos/Family/b.png").exists());
    let albums = slot_store::photo_albums(d.path());
    let names: Vec<&str> = albums.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Family", "Trip to Lisbon"]);
    server.stop();
}

#[test]
fn a_file_that_is_not_a_picture_is_refused_and_leaves_nothing() {
    let (d, server) = start();
    let p = server.port();
    for (target, name) in [
        ("/api/photos", "clip.mp4"),
        ("/api/photos", "notes.txt"),
        ("/api/photos", "pic.gif"),
        ("/api/photos/Trip", "pic.jpg.exe"),
        ("/api/fs/card/Photos", "x.bin"),
    ] {
        let (status, body) = upload(p, target, name, b"x");
        assert_eq!(status, 400, "{name} {body}");
        assert!(body.contains("photos are"), "{body}");
    }
    let left: Vec<_> = walk(&d.path().join("Photos"));
    assert!(left.is_empty(), "{left:?}");
    server.stop();
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    rd.flatten()
        .flat_map(|e| match e.path().is_dir() {
            true => walk(&e.path()),
            false => vec![e.path()],
        })
        .collect()
}

#[test]
fn a_name_the_card_cannot_store_is_refused_as_for_other_files() {
    let (_d, server) = start();
    let (status, body) = upload(server.port(), "/api/photos", "sunset .jpg", b"x");
    assert_eq!(status, 400, "{body}");
    server.stop();
}

#[test]
fn an_upload_over_the_size_limit_is_refused_before_it_is_read() {
    let (d, server) = start();
    let raw = format!(
        "POST /api/photos HTTP/1.1\r\nHost: x\r\nAuthorization: Basic {AUTH}\r\nContent-Type: multipart/form-data; boundary=b\r\nContent-Length: {}\r\n\r\n",
        65 * 1024 * 1024
    );
    let (status, body) = send(server.port(), raw.as_bytes());
    assert_eq!(status, 413, "{body}");
    assert!(body.contains("too large"), "{body}");
    assert!(!d.path().join("Photos").exists() || walk(&d.path().join("Photos")).is_empty());
    server.stop();
}

#[test]
fn other_folders_still_take_any_kind_of_file() {
    let (d, server) = start();
    let (status, body) = upload(server.port(), "/api/guides", "f.bin", b"1");
    assert_eq!(status, 200, "{body}");
    assert!(d.path().join("Guides/f.bin").exists());
    server.stop();
}
