//! Mini-serveur du tableau : 127.0.0.1 seulement, adresse imprévisible, trois routes.
use super::{Board, page};
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub async fn run(listener: TcpListener, board: Arc<Board>) {
    let mut end = tokio::time::interval(Duration::from_secs(1));
    let mut closing = 0;
    loop {
        tokio::select! {
            got = listener.accept() => match got {
                Ok((stream, _)) => { buadive_core::halt::spawn(answer(stream, board.clone())); }
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            },
            _ = end.tick() => {
                if board.forgotten() { board.close(); }
                // Laisse deux secondes à la page pour apprendre la fermeture.
                if board.inner.lock().closed { closing += 1; }
                if closing > 2 { return; }
            }
        }
    }
}

pub(crate) struct Request { pub method: String, pub path: String, pub host: String, pub origin: Option<String>, pub body: Vec<u8> }

pub(crate) async fn read(stream: &mut TcpStream) -> Option<Request> {
    let mut buf = Vec::new();
    let head = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") { break i; }
        if buf.len() > 16_384 { return None; }
        let mut part = [0; 4096];
        let n = stream.read(&mut part).await.ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&part[..n]);
    };
    let text = std::str::from_utf8(&buf[..head]).ok()?.to_string();
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_string(), first.next()?.to_string());
    let header = |name: &str| text.split("\r\n").skip(1).filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string());
    let size: usize = header("content-length").map_or(Some(0), |v| v.parse().ok())?;
    if size > 4_096 { return None; }
    let mut body = buf[head + 4..].to_vec();
    while body.len() < size {
        let mut part = [0; 1024];
        let n = stream.read(&mut part).await.ok().filter(|n| *n > 0)?;
        body.extend_from_slice(&part[..n]);
    }
    body.truncate(size);
    Some(Request { method, path, host: header("host")?, origin: header("origin"), body })
}

pub(crate) async fn reply(stream: &mut TcpStream, status: &str, extra: &str, body: &[u8]) {
    let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{extra}\r\n", body.len());
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body).await;
    let _ = stream.shutdown().await;
}

async fn answer(mut stream: TcpStream, board: Arc<Board>) {
    let Ok(Some(r)) = tokio::time::timeout(Duration::from_secs(5), read(&mut stream)).await else { return };
    let here = format!("127.0.0.1:{}", board.port);
    // Un site qui détourne un nom de domaine vers 127.0.0.1 arrive avec un autre « Host ».
    let known = r.host == here && r.origin.as_ref().is_none_or(|o| *o == format!("http://{here}"));
    let route = r.path.strip_prefix('/').and_then(|p| p.strip_prefix(&board.token)).filter(|_| known);
    // « ?p=2 » ne change que l'affichage, dans la page.
    let route = route.map(|p| if p.len() <= 6 { p.split('?').next().unwrap_or(p) } else { p });
    match (r.method.as_str(), route) {
        ("GET", Some("/")) => {
            let nonce = uuid::Uuid::new_v4().simple().to_string();
            let safe = format!("Content-Type: text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n");
            reply(&mut stream, "200 OK", &safe, page::html().replace("NONCE", &nonce).as_bytes()).await;
        }
        ("GET", Some("/live")) => live(stream, board).await,
        ("POST", Some("/do")) => {
            // Boutons de la page : rien d'autre que ces gestes.
            let v: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
            match v["do"].as_str() {
                Some("focus") => {
                    let count = board.inner.lock().panels.len();
                    board.focus(v["i"].as_u64().map(|i| i as usize).filter(|i| *i < count));
                }
                Some("shut") => if let Some(i) = v["i"].as_u64() { board.shut(i as usize); },
                Some("stop") => { board.stop(); }
                Some("close") => board.close(),
                _ => return reply(&mut stream, "400 Bad Request", "", b"").await,
            }
            reply(&mut stream, "204 No Content", "", b"").await;
        }
        _ => reply(&mut stream, "404 Not Found", "", b"").await,
    }
}

struct Client(Arc<Board>);
impl Client {
    fn new(board: Arc<Board>) -> Self {
        board.clients.fetch_add(1, Ordering::SeqCst);
        board.inner.lock().seen_client = true;
        Self(board)
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        self.0.inner.lock().last_client = Instant::now();
        self.0.clients.fetch_sub(1, Ordering::SeqCst);
    }
}

async fn live(stream: TcpStream, board: Arc<Board>) {
    let _ = stream.set_nodelay(true);
    let (mut input, mut output) = stream.into_split();
    let _client = Client::new(board.clone());
    let mut events = board.tx.subscribe();
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\nretry: 1000\n\n";
    if output.write_all(head.as_bytes()).await.is_err() { return; }
    let mut next = Some(board.snapshot());
    let mut beat = tokio::time::interval(Duration::from_secs(5));
    let mut gone = [0; 64];
    loop {
        // serde_json échappe les retours à la ligne : un événement tient toujours sur une ligne.
        if let Some(e) = next.take() {
            let sent = tokio::time::timeout(Duration::from_secs(10), output.write_all(format!("data: {e}\n\n").as_bytes())).await;
            if !matches!(sent, Ok(Ok(()))) || e == r#"{"t":"closed"}"# { return; }
        }
        tokio::select! {
            got = events.recv() => match got {
                Ok(e) => next = Some(e),
                // Page trop lente : on lui renvoie l'état complet.
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => { events = events.resubscribe(); next = Some(board.snapshot()); }
                Err(_) => return,
            },
            _ = beat.tick() => if output.write_all(b": \n\n").await.is_err() { return },
            n = input.read(&mut gone) => if !matches!(n, Ok(n) if n > 0) { return },
        }
    }
}
