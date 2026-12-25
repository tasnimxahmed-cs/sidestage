//! Asks the running remote what a phone asks, over a real connection.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::Ipv4Addr;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use phone_remote::{Link, Remote, Song, Stage};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

async fn raw(port: u16, request: &[u8]) -> (u16, String) {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.unwrap();
    stream.write_all(request).await.unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).await.unwrap();
    let answer = String::from_utf8_lossy(&answer);
    let status = answer.split(' ').nth(1).map_or(0, |status| status.parse().unwrap());
    let body = answer.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    (status, body.to_owned())
}

async fn get(port: u16, path: &str, code: &str) -> (u16, String) {
    raw(port, format!("GET {path} HTTP/1.1\r\nHost: x\r\nX-Code: {code}\r\n\r\n").as_bytes()).await
}

async fn post(port: u16, code: &str, body: &str) -> (u16, String) {
    let length = body.len();
    let head = format!("POST /load HTTP/1.1\r\nx-code: {code}\r\ncontent-length: {length}\r\n\r\n");
    raw(port, (head + body).as_bytes()).await
}

async fn state(port: u16, code: &str) -> Value {
    let (status, body) = get(port, "/state", code).await;
    assert_eq!(status, 200);
    serde_json::from_str(&body).unwrap()
}

fn show_with_songs() -> Stage {
    let stage = Stage::default();
    stage.update(|show| {
        show.link = Link::Online;
        show.songs = [3, 1, 2].map(|slot| Song { slot, name: format!("Song {slot}") }).to_vec();
        show.current = Some(3);
    });
    stage
}

async fn start(stage: &Stage) -> (Remote, String, mpsc::Receiver<u8>) {
    let (asked, loads) = mpsc::channel();
    let remote = Remote::start(0, stage, move |slot| asked.send(slot).is_ok()).await.unwrap();
    let code = remote.invitation(None).code;
    (remote, code, loads)
}

#[tokio::test]
async fn the_page_and_its_files_are_there_without_a_code() {
    let (remote, _, _) = start(&show_with_songs()).await;
    let (status, page) = get(remote.port(), "/", "").await;
    assert_eq!(status, 200);
    let files = page.split('"').filter(|text| text.starts_with('/'));
    let mut count = 0;
    for file in files.chain(["/atkinson.woff2"]) {
        assert_eq!(get(remote.port(), file, "").await.0, 200, "{file}");
        count += 1;
    }
    assert_eq!(count, 4);
    assert_eq!(get(remote.port(), "/../Cargo.toml", "").await.0, 404);
}

#[tokio::test]
async fn without_the_code_nothing_is_told_or_loaded() {
    let (remote, code, loads) = start(&show_with_songs()).await;
    for wrong in ["", "AAAAAAAA", &code[1..], &format!("{code}A")] {
        assert_eq!(get(remote.port(), "/state", wrong).await, (403, String::new()));
    }
    let press = json!({ "slot": 1, "from": 3, "at": 0 }).to_string();
    assert_eq!(post(remote.port(), "AAAAAAAA", &press).await.0, 403);
    assert!(loads.try_recv().is_err());
    assert_eq!(remote.invitation(None).phones, 0);
}

#[tokio::test]
async fn a_press_loads_that_song_once() {
    let stage = show_with_songs();
    let (remote, code, loads) = start(&stage).await;
    let port = remote.port();
    let seen = state(port, &code).await;
    assert_eq!((&seen["now"]["name"], &seen["next"]["slot"]), (&json!("Song 3"), &json!(1)));
    let press = json!({ "slot": 1, "from": seen["current"], "at": seen["clock"] }).to_string();
    assert_eq!(post(port, &code, &press).await.0, 202);
    assert_eq!(post(port, &code, &press).await, (409, "\"busy\"".into()));
    stage.update(|show| show.current = Some(1));
    assert_eq!(post(port, &code, &press).await, (409, "\"moved\"".into()));
    assert_eq!(loads.try_iter().collect::<Vec<_>>(), [1]);
    assert_eq!(remote.invitation(None).phones, 1);
}

#[tokio::test]
async fn a_waiting_phone_hears_of_a_change_at_once() {
    let stage = show_with_songs();
    let (remote, code, _loads) = start(&stage).await;
    let version = state(remote.port(), &code).await["version"].clone();
    let began = Instant::now();
    let path = format!("/state?seen={version}");
    let later = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        stage.update(|show| show.link = Link::Lost);
    };
    let ((_, body), ()) = tokio::join!(get(remote.port(), &path, &code), later);
    let took = began.elapsed();
    assert!(took >= Duration::from_millis(90) && took < Duration::from_millis(700), "{took:?}");
    let news: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(news["link"], "lost");
    let press = json!({ "slot": 1, "from": 3, "at": news["clock"] }).to_string();
    assert_eq!(post(remote.port(), &code, &press).await, (409, "\"offline\"".into()));
}

#[tokio::test]
async fn nonsense_does_no_harm() {
    let (remote, code, loads) = start(&show_with_songs()).await;
    let port = remote.port();
    let long = vec![b'a'; 20_000];
    for bad in [
        &b"\r\n\r\n"[..],
        b"GET\r\n\r\n",
        b"GET / HTTP/1.1\r\nnothing\r\n\r\n",
        b"\xff\xfe\r\n\r\n",
    ] {
        assert_eq!(raw(port, bad).await.0, 400, "{bad:?}");
    }
    // Cut off while it is still being sent, so writing or reading may fail.
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.unwrap();
    let _ = stream.write_all(&long).await;
    let _ = stream.read_to_end(&mut Vec::new()).await;
    for body in ["", "{", "[]", r#"{"slot":300,"from":3,"at":0}"#, r#"{"slot":1,"from":3,"at":-1}"#]
    {
        assert_eq!(post(port, &code, body).await.0, 400, "{body}");
    }
    assert_eq!(post(port, &code, &"x".repeat(300)).await.0, 400);
    assert!(loads.try_recv().is_err());
    assert_eq!(get(port, "/", "").await.0, 200);
}

#[tokio::test]
async fn switching_off_cuts_everyone_off() {
    let stage = show_with_songs();
    let (remote, code, _loads) = start(&stage).await;
    let port = remote.port();
    let version = state(port, &code).await["version"].clone();
    let mut waiting = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.unwrap();
    let ask = format!("GET /state?seen={version} HTTP/1.1\r\nX-Code: {code}\r\n\r\n");
    waiting.write_all(ask.as_bytes()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    drop(remote);
    let mut answer = Vec::new();
    let _ = waiting.read_to_end(&mut answer).await;
    assert!(answer.is_empty());
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.is_err());
}

#[tokio::test]
async fn each_time_there_is_another_code() {
    let stage = show_with_songs();
    let (first, code, _a) = start(&stage).await;
    let (_second, other, _b) = start(&stage).await;
    assert_ne!(code, other);
    assert!(code.len() == 8 && code.chars().all(|c| c.is_ascii_alphanumeric()));
    if let Some(address) = first.invitation(None).address {
        assert!(address.starts_with("http://") && address.ends_with(&format!(":{}", first.port())));
        assert!(first.invitation(None).picture.is_some_and(|picture| picture.size >= 21));
    }
}
