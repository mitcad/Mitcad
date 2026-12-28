// SPDX-License-Identifier: MIT
//! What the tests of this binary share to make their build trees: the ctest
//! and cmake to run, a path in a CMake script, a scratch folder, and the
//! fake cluster nodes' agents. No test of its own.

use std::fs;
#[cfg(target_os = "linux")]
use std::io::{Read, Write};
#[cfg(target_os = "linux")]
use std::net::TcpListener;
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::sync::{Arc, Mutex};
#[cfg(target_os = "linux")]
use std::thread;
#[cfg(target_os = "linux")]
use std::time::Duration;

/// The program named by the variable, else `default` on the PATH.
pub fn program(variable: &str, default: &str) -> String {
    std::env::var(variable)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

/// A path as a CMake bracket argument.
pub fn bracket(path: &Path) -> String {
    format!("[==[{}]==]", path.display())
}

/// The scratch folder of a test, empty but for the folders named.
pub fn scratch(test: &str, folders: &[&str]) -> PathBuf {
    let root =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{test}-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    fs::create_dir_all(&root).unwrap();
    for folder in folders {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    root
}

/// What a node of 16 GiB and 20 threads with 12 GiB available tells, with
/// `cpu` % load.
#[cfg(target_os = "linux")]
pub fn reading(cpu: f64) -> String {
    let cores = vec!["0.0"; 20].join(", ");
    format!(
        "{{\"cpu\": {cpu}, \"cores\": [{cores}], \"mem\": {{\"total\": {}, \"available\": {}}}}}",
        16_u64 << 30,
        12_u64 << 30
    )
}

/// Answers each connection with the agent's JSON of the moment.
#[cfg(target_os = "linux")]
pub fn serve(listener: TcpListener, json: Arc<Mutex<String>>) {
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
            let mut request = Vec::new();
            let mut buffer = [0_u8; 512];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(n) if n > 0 => request.extend_from_slice(&buffer[..n]),
                    _ => break,
                }
            }
            let body = json.lock().unwrap().clone();
            let _ = write!(
                stream,
                "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{body}"
            );
        }
    });
}
