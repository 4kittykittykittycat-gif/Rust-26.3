//! Java servers from a browser, through a WebSocket relay (o_xer's 26.x relay protocol:
//! `wss://<relay>/minecraft?target=<host>:<port>`, raw Minecraft bytes in binary frames).
//!
//! A browser has no TCP. The game end of each connection is one end of an in-memory pipe;
//! the page opens the WebSocket and moves bytes between it and the pipe's other end
//! (`push`, `take`), polled from the page's main thread like `peer`'s data channels. The
//! connecting thread asks for a socket (`open`) and waits until the page reports it open or
//! failed. The pipes are marked remote, so the connection is compressed as one over TCP.
use chromium_protocol::connection::Pipe;
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering},
    },
};
use web_time::{Duration, Instant};

/// The page's main thread uses these: never parked (Atomics.wait), only spun, and held
/// only for map work.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    loop {
        match mutex.try_lock() {
            Ok(guard) => return guard,
            Err(std::sync::TryLockError::Poisoned(error)) => return error.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => std::hint::spin_loop(),
        }
    }
}

enum State {
    Waiting,
    /// Open to this `host:port`: the typed address's SRV target where it has one.
    Open(String),
    Failed(String),
}

/// Sockets the page has yet to open: `(id, "host:port")`.
static REQUESTS: Mutex<VecDeque<(u32, String)>> = Mutex::new(VecDeque::new());
/// Each connection's state, by id, until the connecting thread has seen it open or fail.
static STATES: Mutex<Option<HashMap<u32, State>>> = Mutex::new(None);
/// The page's end of each connection, by id.
static BRIDGES: Mutex<Option<HashMap<u32, Pipe>>> = Mutex::new(None);
static NEXT: AtomicU32 = AtomicU32::new(1);

/// Opens the page's relay list (relay.js), where the player picks the relay.
pub fn open_settings() {
    #[cfg(target_family = "wasm")]
    {
        #[wasm_bindgen::prelude::wasm_bindgen]
        extern "C" {
            #[wasm_bindgen(js_namespace = globalThis, js_name = chromiumOpenRelays)]
            fn open_relays();
        }
        open_relays();
    }
}

/// `host:port` as the relay parses it: IPv6 literals in brackets.
fn target(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// Opens a connection to `host:port` through the page's relay: the game end, once the
/// WebSocket is open, and the endpoint it reached (`ServerNameResolver`: the address's
/// `_minecraft._tcp` SRV target, which the page looks up, else the address itself; the
/// handshake names it, as vanilla's does). Blocks the calling (connection) thread, never
/// the page.
pub fn open(host: &str, port: u16, timeout: Duration) -> Result<(Pipe, String, u16), String> {
    let (page, game) = Pipe::remote_pair();
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    lock(&BRIDGES).get_or_insert_with(HashMap::new).insert(id, page);
    lock(&STATES).get_or_insert_with(HashMap::new).insert(id, State::Waiting);
    lock(&REQUESTS).push_back((id, target(host, port)));
    let deadline = Instant::now() + timeout;
    loop {
        let state = lock(&STATES).as_mut().and_then(|s| match s.get(&id) {
            Some(State::Waiting) => None,
            _ => s.remove(&id),
        });
        match state {
            Some(State::Open(reached)) => {
                let (reached_host, reached_port) =
                    chromium_protocol::servers::parse_address(&reached)
                        .unwrap_or_else(|| (host.to_owned(), port));
                return Ok((game, reached_host, reached_port));
            }
            Some(State::Failed(reason)) => {
                close(id);
                return Err(reason);
            }
            _ => {}
        }
        if Instant::now() >= deadline {
            lock(&STATES).as_mut().map(|s| s.remove(&id));
            lock(&REQUESTS).retain(|(r, _)| *r != id);
            close(id);
            return Err("Connection timed out: the relay did not answer".into());
        }
        chromium_threads::sleep(Duration::from_millis(10));
    }
}

/// The next socket the page should open: `(id, "host:port")`.
pub fn next_request() -> Option<(u32, String)> {
    lock(&REQUESTS).pop_front()
}

/// The page's WebSocket for `id` opened, to `reached` (`host:port`).
pub fn opened(id: u32, reached: &str) {
    if let Some(state) = lock(&STATES).as_mut().and_then(|s| s.get_mut(&id)) {
        *state = State::Open(reached.to_owned());
    }
}

/// The page's WebSocket for `id` could not open.
pub fn failed(id: u32, reason: &str) {
    if let Some(state) = lock(&STATES).as_mut().and_then(|s| s.get_mut(&id)) {
        *state = State::Failed(reason.to_owned());
    }
}

/// Bytes that arrived on the WebSocket, for the game; false once the connection closed.
pub fn push(id: u32, data: &[u8]) -> bool {
    lock(&BRIDGES).as_ref().and_then(|b| b.get(&id)).is_some_and(|pipe| pipe.push(data))
}

/// Up to `max` bytes the game sent, for the WebSocket, and whether the connection
/// closed with nothing left to send.
pub fn take(id: u32, max: usize) -> (Vec<u8>, bool) {
    match lock(&BRIDGES).as_ref().and_then(|b| b.get(&id)) {
        Some(pipe) => pipe.take_available(max),
        None => (Vec::new(), true),
    }
}

/// The WebSocket closed: the connection ends on the game's side too.
pub fn close(id: u32) {
    close_because(id, None);
}

/// The WebSocket closed for `reason` (the relay's close reason), which the game shows.
pub fn close_because(id: u32, reason: Option<&str>) {
    let pipe = lock(&BRIDGES).as_mut().and_then(|b| b.remove(&id));
    if let Some(pipe) = pipe {
        match reason {
            Some(reason) => pipe.shutdown_with(reason),
            None => pipe.shutdown(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn an_opened_connection_carries_bytes_both_ways() {
        let opener = std::thread::spawn(|| open("play.example.com", 25565, Duration::from_secs(5)));
        let (id, target) = loop {
            if let Some(request) = next_request() {
                break request;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        assert_eq!(target, "play.example.com:25565");
        opened(id, "mc.example.net:25681");
        let (mut game, host, port) = opener.join().unwrap().expect("opened");
        assert_eq!((host.as_str(), port), ("mc.example.net", 25681));
        game.write_all(b"hello").unwrap();
        assert_eq!(take(id, 1024), (b"hello".to_vec(), false));
        assert!(push(id, b"world"));
        let mut got = [0; 5];
        game.read_exact(&mut got).unwrap();
        assert_eq!(&got, b"world");
        close(id);
        assert!(!push(id, b"late"));
    }

    #[test]
    fn a_failed_connection_reports_why() {
        let opener = std::thread::spawn(|| open("::1", 25566, Duration::from_secs(5)));
        let (id, target) = loop {
            if let Some(request) = next_request() {
                break request;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        assert_eq!(target, "[::1]:25566");
        failed(id, "private destinations are disabled");
        assert_eq!(opener.join().unwrap().err().as_deref(), Some("private destinations are disabled"));
    }
}
