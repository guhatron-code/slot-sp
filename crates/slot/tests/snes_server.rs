#![cfg(feature = "snes")]

use slot::server::Server;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

const AUTH: &str = "c2xvdDoxMjM0";

fn start() -> (tempfile::TempDir, Server) {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(dir.path().to_path_buf(), 0, "1234".to_string()).unwrap();
    (dir, server)
}

fn send(port: u16, raw: &[u8]) -> (u16, Vec<u8>) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    s.write_all(raw).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&out[..split]).into_owned();
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    (status, out[split + 4..].to_vec())
}

fn get(port: u16, target: &str) -> (u16, Vec<u8>) {
    let raw = format!("GET {target} HTTP/1.1\r\nHost: x\r\nAuthorization: Basic {AUTH}\r\n\r\n");
    send(port, raw.as_bytes())
}

fn upload(port: u16, target: &str, name: &str, data: &[u8]) -> u16 {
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
    send(port, &raw).0
}

fn put(root: &Path, rel: &str, data: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
}

fn json(body: &[u8]) -> serde_json::Value {
    serde_json::from_slice(body).unwrap_or_else(|e| panic!("{e}"))
}

fn names(v: &serde_json::Value) -> Vec<String> {
    let mut names: Vec<String> = v["games"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["displayName"].as_str().unwrap_or_default().to_string())
        .collect();
    names.sort();
    names
}

#[test]
fn snes_is_one_of_the_served_platforms() {
    let (_d, server) = start();
    let (status, body) = get(server.port(), "/api/tags");
    assert_eq!(status, 200);
    let tags: Vec<String> = json(&body)["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap().to_string())
        .collect();
    assert!(tags.contains(&"SNES".to_string()), "{tags:?}");
    assert!(tags.contains(&"GBA".to_string()), "{tags:?}");
    server.stop();
}

#[test]
fn snes_games_are_listed_under_their_own_tag() {
    let (d, server) = start();
    put(d.path(), "Games/SNES/Kart.sfc", &[0u8; 0x200]);
    put(d.path(), "Games/SNES/Kart.srm", b"save");
    put(d.path(), "Games/GBA/Alpha.gba", b"alpha-rom");
    let (status, body) = get(server.port(), "/api/games/snes");
    assert_eq!(status, 200);
    let v = json(&body);
    assert_eq!(v["platform"], "SNES");
    assert_eq!(v["displayName"], "Super Nintendo");
    assert_eq!(names(&v), ["Kart"]);
    server.stop();
}

#[test]
fn a_snes_cart_picture_is_served() {
    let (d, server) = start();
    put(d.path(), "Games/SNES/Kart.sfc", &[0u8; 0x200]);
    let (status, body) = get(server.port(), "/api/games/SNES/0/cart");
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    assert_eq!(&body[..4], b"RIFF");
    assert_eq!(&body[8..12], b"WEBP");
    server.stop();
}

#[test]
fn an_uploaded_snes_rom_lands_in_its_folder_and_is_listed() {
    let (d, server) = start();
    std::fs::create_dir_all(d.path().join("Games/SNES")).unwrap();
    let status = upload(server.port(), "/api/roms/SNES", "Zelda.smc", &[7u8; 4096]);
    assert_eq!(status, 200);
    assert_eq!(
        std::fs::read(d.path().join("Games/SNES/Zelda.smc")).unwrap(),
        vec![7u8; 4096]
    );
    let status = upload(server.port(), "/api/roms/SNES", "Stray.gba", &[1u8; 64]);
    assert_eq!(status, 200);
    let (_, body) = get(server.port(), "/api/games/SNES");
    assert_eq!(names(&json(&body)), ["Zelda"]);
    server.stop();
}
