use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use std::{fs, io, thread};

use serde_json::json;
use store::is_inside;

/// How long somebody may take to ask or to listen.
const PATIENCE: Duration = Duration::from_secs(10);
/// More than any browser writes in front of a request.
const LONGEST: u64 = 64 * 1024;

/// Gives out the files of a folder to this computer only, until it is stopped. Says as the first line where.
pub fn serve(folder: &Path, port: u16) -> io::Result<()> {
    let folder: Arc<PathBuf> = Arc::new(fs::canonicalize(folder)?);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let address = format!("http://{}/", listener.local_addr()?);
    writeln!(io::stdout(), "{}", json!({ "address": address, "folder": *folder }))?;
    for stream in listener.incoming() {
        let folder = Arc::clone(&folder);
        let answer = move || {
            if let Err(error) = stream.and_then(|stream| talk(&stream, &folder)) {
                tracing::debug!(%error, "somebody went away");
            }
        };
        if let Err(error) = thread::Builder::new().spawn(answer) {
            tracing::warn!(%error, "too many ask at once");
        }
    }
    Ok(())
}

/// Answers all requests of one connection.
fn talk(stream: &TcpStream, folder: &Path) -> io::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let mut reader = BufReader::new(stream);
    loop {
        let mut lines = reader.by_ref().take(LONGEST).lines();
        let Some(first) = lines.next().transpose()? else { return Ok(()) };
        // A page elsewhere can give this computer a name of its own, to read what is here. Nothing else matters.
        let mut is_foreign = false;
        while let Some(line) = lines.next().transpose()?.filter(|line| !line.is_empty()) {
            let host = line.split_once(':').filter(|(name, _)| name.eq_ignore_ascii_case("host"));
            is_foreign |= host.is_some_and(|(_, host)| !is_here(host.trim()));
        }
        let mut words = first.split(' ');
        let (method, target) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
        let (status, kind, content) = match method {
            _ if is_foreign => ("403 Forbidden", "text/plain", b"Only for this computer".to_vec()),
            "GET" | "HEAD" => find(folder, target),
            _ => ("405 Method Not Allowed", "text/plain", b"Only GET and HEAD".to_vec()),
        };
        write!(
            &*stream,
            "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\n\
             X-Content-Type-Options: nosniff\r\n\r\n",
            content.len()
        )?;
        if method != "HEAD" {
            (&*stream).write_all(&content)?;
        }
    }
}

/// Whether an address, with or without a port, is one of this computer that nobody else can give away.
fn is_here(host: &str) -> bool {
    matches!(host.split(':').next(), Some("localhost" | "127.0.0.1"))
}

fn find(folder: &Path, target: &str) -> (&'static str, &'static str, Vec<u8>) {
    let missing = || ("404 Not Found", "text/plain", b"There is no such file".to_vec());
    let path = target.split(['?', '#']).next().unwrap_or_default().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let Some(path) = unescaped(path).filter(|path| is_inside(path)) else { return missing() };
    let Ok(content) = fs::read(folder.join(&path)) else { return missing() };
    let kind = match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "woff2" => "font/woff2",
        "txt" | "dat" | "ldr" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    ("200 OK", kind, content)
}

/// Undoes `%20` and the like.
fn unescaped(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut out = Vec::new();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let digits = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?);
        } else {
            out.push(byte);
        }
    }
    String::from_utf8(out).ok()
}
