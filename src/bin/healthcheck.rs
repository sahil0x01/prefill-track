//! Container health check. Uses a plain TCP request so the runtime image
//! needs neither curl nor a shell installed.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

fn main() {
    let timeout = Duration::from_secs(4);
    let address = (std::env::var("HEALTHCHECK_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into()))
        .to_socket_addrs()
        .ok()
        .and_then(|mut addrs| addrs.next());
    let Some(address) = address else {
        std::process::exit(1);
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&address, timeout) else {
        std::process::exit(1);
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    if stream
        .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .is_err()
    {
        std::process::exit(1);
    }
    let mut response = String::new();
    if stream.read_to_string(&mut response).is_err() {
        std::process::exit(1);
    }
    if response.starts_with("HTTP/1.1 200") || response.starts_with("HTTP/1.0 200") {
        return;
    }
    std::process::exit(1);
}
