//! P2PS-03: the player overlay server keeps a bounded number of connection threads and gives
//! every request head a total deadline from `accept`. Only connects to 127.0.0.1.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use nuvio_player::PlayerUiServer;
use nuvio_player::player_http::{HEADER_DEADLINE, MAX_CONNECTIONS};

const PAGE: &str = "<html><body>controls</body></html>";

fn temp_root(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("nuvio-rs-ui-limits-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("player-ui");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("controls.html"), PAGE).unwrap();
    root
}

fn get_controls(address: SocketAddr) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    stream
        .write_all(b"GET /controls.html HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
        .unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    String::from_utf8_lossy(&response).into_owned()
}

/// Waits until the server closes `stream` (EOF or reset); returns how long it took.
fn wait_closed(stream: &mut TcpStream, limit: Duration) -> Option<Duration> {
    let start = Instant::now();
    stream.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
    let mut byte = [0u8; 1];
    while start.elapsed() < limit {
        match stream.read(&mut byte) {
            Ok(0) => return Some(start.elapsed()),
            Ok(_) => {}
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return Some(start.elapsed()),
        }
    }
    None
}

#[cfg(windows)]
fn own_thread_count() -> Option<usize> {
    let output = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!("(Get-Process -Id {}).Threads.Count", std::process::id()),
        ])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

#[cfg(target_os = "linux")]
fn own_thread_count() -> Option<usize> {
    Some(std::fs::read_dir("/proc/self/task").ok()?.count())
}

#[cfg(not(any(windows, target_os = "linux")))]
fn own_thread_count() -> Option<usize> {
    None
}

#[test]
fn idle_connections_keep_threads_bounded_and_a_normal_request_still_succeeds() {
    let root = temp_root("idle");
    let server = PlayerUiServer::start(&root, None).unwrap();
    let address = server.address();
    assert!(get_controls(address).ends_with(PAGE));

    let before = own_thread_count();
    // A client that drips its request head one byte at a time (each byte would renew a plain
    // read timeout) is cut at the deadline from accept.
    let drip = std::thread::spawn(move || {
        let mut stream = TcpStream::connect(address).unwrap();
        let start = Instant::now();
        while start.elapsed() < HEADER_DEADLINE * 3 {
            if stream.write_all(b"G").is_err() {
                return Some(start.elapsed());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        None
    });
    std::thread::sleep(Duration::from_millis(100));
    let mut idle: Vec<TcpStream> = (0..200).map(|_| TcpStream::connect(address).unwrap()).collect();
    std::thread::sleep(Duration::from_millis(500));

    if let (Some(before), Some(during)) = (before, own_thread_count()) {
        eprintln!("threads before={before} with 200 idle connections={during}");
        // Before the fix: +200 threads. Now at most one per connection slot (+ slack for the
        // runtime's own threads).
        assert!(
            during <= before + MAX_CONNECTIONS + 4,
            "before={before} during={during}"
        );
    }

    // Connections over the limit are closed right away.
    let closed_fast = idle
        .iter_mut()
        .filter_map(|stream| wait_closed(stream, Duration::from_millis(200)))
        .count();
    assert!(
        closed_fast >= 200 - MAX_CONNECTIONS,
        "closed right away: {closed_fast}"
    );

    // The slow client and the held connections are cut at the header deadline, not later.
    let dripped = drip
        .join()
        .unwrap()
        .expect("a slow request head outlived the deadline");
    eprintln!("slow request head closed after {dripped:?}");
    assert!(
        dripped >= HEADER_DEADLINE - Duration::from_secs(1),
        "closed too early: {dripped:?}"
    );
    assert!(
        dripped <= HEADER_DEADLINE + Duration::from_secs(2),
        "closed too late: {dripped:?}"
    );
    for stream in &mut idle {
        assert!(
            wait_closed(stream, Duration::from_secs(2)).is_some(),
            "an idle connection outlived the header deadline"
        );
    }

    // The 200 client sockets are still open on our side, yet the overlay page loads normally.
    let response = get_controls(address);
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(response.ends_with(PAGE), "{response}");
    drop(idle);
}
