//! Just enough of HTTP for one page. Anyone on the network can reach this, so everything has a
//! limit: the size of a request, the time it takes, and how many there are at once.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

use crate::rules::Press;
use crate::{Shared, lock};

const LARGEST_REQUEST: usize = 8 * 1024;
const LARGEST_BODY: usize = 256;
const MOST_AT_ONCE: usize = 32;
const PATIENCE: Duration = Duration::from_secs(3);
/// How long a phone waits for news before it asks again. Also how it notices that it lost contact.
const NEWS_AFTER: Duration = Duration::from_secs(1);
/// Makes guessing the code hopeless.
const WRONG_CODE_PAUSE: Duration = Duration::from_millis(500);

/// The page may load its own files and talk to this computer, and nothing else.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
    connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

struct Request {
    method: String,
    path: String,
    query: String,
    code: String,
    body: Vec<u8>,
}

struct Reply {
    status: &'static str,
    kind: &'static str,
    body: Vec<u8>,
}

impl Reply {
    fn page(kind: &'static str, body: &[u8]) -> Self {
        Self { status: "200 OK", kind, body: body.to_vec() }
    }

    fn json(status: &'static str, value: &impl serde::Serialize) -> Self {
        let body = serde_json::to_vec(value).unwrap_or_default();
        Self { status, kind: "application/json", body }
    }

    fn empty(status: &'static str) -> Self {
        Self { status, kind: "text/plain", body: Vec::new() }
    }
}

pub async fn serve(listener: TcpListener, shared: Arc<Shared>) {
    let places = Arc::new(Semaphore::new(MOST_AT_ONCE));
    // Ends with this function, so switching off also cuts off whoever is connected.
    let mut open = JoinSet::new();
    loop {
        while open.try_join_next().is_some() {}
        let Ok((stream, from)) = listener.accept().await else {
            // For example too many open files. Pause so this does not spin.
            sleep(Duration::from_millis(200)).await;
            continue;
        };
        let Ok(place) = Arc::clone(&places).try_acquire_owned() else { continue };
        let shared = Arc::clone(&shared);
        open.spawn(async move {
            answer(stream, from.ip(), &shared).await;
            drop(place);
        });
    }
}

async fn answer(mut stream: TcpStream, from: IpAddr, shared: &Shared) {
    let _ = stream.set_nodelay(true);
    let Ok(request) = timeout(PATIENCE, read(&mut stream)).await else { return };
    let reply = match request {
        Some(request) => reply(&request, from, shared).await,
        None => Reply::empty("400 Bad Request"),
    };
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\
         Cache-Control: no-store\r\nContent-Security-Policy: {POLICY}\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\r\n",
        reply.status,
        reply.kind,
        reply.body.len(),
    );
    let send = async {
        stream.write_all(head.as_bytes()).await?;
        stream.write_all(&reply.body).await?;
        stream.shutdown().await
    };
    let _ = timeout(PATIENCE, send).await;
}

/// `None` if it is not a request that this page makes.
async fn read(stream: &mut TcpStream) -> Option<Request> {
    let mut bytes = Vec::with_capacity(1024);
    let end = loop {
        if let Some(at) = bytes.windows(4).position(|four| four == b"\r\n\r\n") {
            break at;
        }
        if bytes.len() > LARGEST_REQUEST || stream.read_buf(&mut bytes).await.ok()? == 0 {
            return None;
        }
    };
    let head = std::str::from_utf8(bytes.get(..end)?).ok()?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_owned(), first.next()?);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let (path, query) = (path.to_owned(), query.to_owned());
    let mut code = String::new();
    let mut length = 0;
    for line in lines {
        let (name, value) = line.split_once(':')?;
        if name.eq_ignore_ascii_case("x-code") {
            code = value.trim().to_owned();
        } else if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().ok()?;
        }
    }
    if length > LARGEST_BODY {
        return None;
    }
    let mut body = bytes.split_off(end + 4);
    while body.len() < length {
        if stream.read_buf(&mut body).await.ok()? == 0 {
            return None;
        }
    }
    body.truncate(length);
    Some(Request { method, path, query, code, body })
}

async fn reply(request: &Request, from: IpAddr, shared: &Shared) -> Reply {
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => {
            Reply::page("text/html; charset=utf-8", include_bytes!("../page/index.html"))
        }
        ("GET", "/remote.js") => {
            Reply::page("text/javascript; charset=utf-8", include_bytes!("../page/remote.js"))
        }
        ("GET", "/remote.css") => {
            Reply::page("text/css; charset=utf-8", include_bytes!("../page/remote.css"))
        }
        // The app's own colors and sizes, so the two can never differ.
        ("GET", "/tokens.css") => {
            Reply::page("text/css; charset=utf-8", include_bytes!("../../../src/styles/tokens.css"))
        }
        ("GET", "/atkinson.woff2") => {
            Reply::page("font/woff2", include_bytes!("../page/atkinson.woff2"))
        }
        // The page sends the code in a header of its own. No other website can make a phone or the
        // laptop do that, because this never agrees to it.
        ("GET", "/state") | ("POST", "/load") if !is_code(&request.code, &shared.code) => {
            sleep(WRONG_CODE_PAUSE).await;
            Reply::empty("403 Forbidden")
        }
        ("GET", "/state") => {
            shared.saw(from);
            state(&request.query, shared).await
        }
        ("POST", "/load") => load(&request.body, shared),
        _ => Reply::empty("404 Not Found"),
    }
}

fn is_code(given: &str, code: &str) -> bool {
    given.len() == code.len()
        // Every letter is compared, so the time it takes tells nothing.
        && given.bytes().zip(code.bytes()).fold(0, |wrong, (a, b)| wrong | (a ^ b)) == 0
}

/// Answers at once if the phone has not seen the present state, and otherwise when it changes.
async fn state(query: &str, shared: &Shared) -> Reply {
    let seen = query.strip_prefix("seen=").and_then(|seen| seen.parse::<u64>().ok());
    let mut show = shared.show.clone();
    let _ = timeout(NEWS_AFTER, show.wait_for(|show| Some(show.version()) != seen)).await;
    let show = show.borrow().clone();
    Reply::json("200 OK", &show.view(shared.clock()))
}

fn load(body: &[u8], shared: &Shared) -> Reply {
    let Ok(press) = serde_json::from_slice::<Press>(body) else {
        return Reply::empty("400 Bad Request");
    };
    let show = shared.show.borrow().clone();
    let mut guard = lock(&shared.guard);
    let answer = guard.check(press, &show, shared.clock());
    drop(guard);
    match answer {
        Ok(slot) if (shared.load)(slot) => Reply::empty("202 Accepted"),
        Ok(_) => Reply::json("409 Conflict", &crate::rules::Refusal::Offline),
        Err(refusal) => Reply::json("409 Conflict", &refusal),
    }
}
