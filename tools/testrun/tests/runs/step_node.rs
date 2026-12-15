// SPDX-License-Identifier: MIT
//! A check's heavy step on a cluster node (mitcad#2995), with fake nodes.
//!
//! Two nodes listed at loopback addresses of their own (127.0.0.6 and
//! 127.0.0.7), each with a fake agent of this test on one port
//! (`MITCAD_CLUSTER_AGENT_PORT`): node-a busy (50 % CPU), node-b idle (5 %),
//! both with 12 GiB of 16 GiB available. A fake `ssh` first on the `PATH`
//! runs the node's command here, or fails as a lost node (exit 255) for an
//! address with a marker file beside it.
//!
//! - The step goes to the least loaded node, with its exit status, its
//!   output in the log, distcc's hosts naming that node `localhost` and
//!   cargo's jobs within the memory limit.
//! - While a step holds node-b, the next one takes node-a.
//! - A lost node, too little memory and the switch off: exit 75, the
//!   reason on the standard error, so that the caller runs it here.
//! - A need above what a node may give: the nodes measured against the
//!   capped floor, and the line says so (mitcad#4818).
//!
//! Linux only: the other loopback addresses are not there on macOS, and the
//! cluster is a Linux check's.
#![cfg(target_os = "linux")]

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// The nodes' addresses, names and CPU loads (%).
const NODES: [(&str, &str, f64); 2] = [("127.0.0.6", "node-a", 50.0), ("127.0.0.7", "node-b", 5.0)];

/// What a node of 16 GiB and 20 threads with 12 GiB available tells.
fn reading(cpu: f64) -> String {
    let cores = vec!["0.0"; 20].join(", ");
    format!(
        "{{\"cpu\": {cpu}, \"cores\": [{cores}], \"mem\": {{\"total\": {}, \"available\": {}}}}}",
        16_u64 << 30,
        12_u64 << 30
    )
}

/// The scratch folder of a test, empty.
fn scratch(test: &str) -> PathBuf {
    let root =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{test}-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    fs::create_dir_all(&root).unwrap();
    root
}

/// A fake `ssh` in `bin`: the options dropped, the address the word before
/// `--`; with `ssh.lost-<address>` beside it a lost node (exit 255), else
/// the command after `--` run here, with the nodes' temporary folder
/// `node-tmp` beside `bin` (a node's `/tmp`, which the node's side sweeps).
fn fake_ssh(bin: &Path) {
    fs::create_dir_all(bin).unwrap();
    let script = bin.join("ssh");
    fs::write(
        &script,
        "#!/bin/sh\n\
         address=\n\
         while [ $# -gt 0 ] && [ \"$1\" != -- ]; do address=$1; shift; done\n\
         shift\n\
         if [ -f \"$0.lost-$address\" ]; then\n\
         \x20 echo \"ssh: connect to host $address port 22: No route to host\" >&2\n\
         \x20 exit 255\n\
         fi\n\
         TMPDIR=\"${0%/bin/ssh}/node-tmp\"\n\
         export TMPDIR\n\
         mkdir -p \"$TMPDIR\"\n\
         exec sh -c \"$*\"\n",
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Answers each connection with the agent's JSON.
fn serve(listener: TcpListener, json: String) {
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
            let _ = write!(
                stream,
                "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{json}"
            );
        }
    });
}

/// The fake agents, on one port at both addresses, each with its node's
/// load; the port.
fn agents() -> u16 {
    for _ in 0..50 {
        let first = TcpListener::bind((NODES[0].0, 0)).unwrap();
        let port = first.local_addr().unwrap().port();
        let Ok(second) = TcpListener::bind((NODES[1].0, port)) else {
            continue;
        };
        serve(first, reading(NODES[0].2));
        serve(second, reading(NODES[1].2));
        return port;
    }
    panic!("no port free at both loopback addresses");
}

/// A cluster folder listing the two nodes, its switch on or off.
fn cluster(root: &Path, name: &str, on: bool) -> PathBuf {
    let dir = root.join(name);
    fs::create_dir_all(&dir).unwrap();
    let listed: String = NODES
        .iter()
        .enumerate()
        .map(|(i, (ip, host, _))| format!("{ip} aa:bb:cc:dd:ee:1{i} {host} seen\n"))
        .collect();
    fs::write(dir.join("nodes.txt"), listed).unwrap();
    if on {
        fs::write(dir.join("enabled"), "").unwrap();
    }
    dir
}

/// The runner's `--step-on-node` with the cluster's folder, its own
/// options and the command, started.
fn start(root: &Path, cluster: &Path, port: u16, options: &[&str], command: &[&str]) -> Child {
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"))
        .current_dir(root)
        .args(["--step-on-node", "--no-cgroup", "--cluster"])
        .arg(cluster)
        .args(options)
        .arg("--")
        .args(command)
        .env("PATH", path)
        .env("MITCAD_CLUSTER_AGENT_PORT", port.to_string())
        .env("DISTCC_HOSTS", "127.0.0.6/16,lzo 127.0.0.7/16,lzo")
        .env("CARGO_BUILD_JOBS", "8")
        .env_remove("MITCAD_CARGO_JOB_MIB")
        .env_remove("MITCAD_CLUSTER")
        .env_remove("MITCAD_CLUSTER_USER")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Its exit status and what it said.
fn finish(child: Child) -> (Option<i32>, String) {
    let Output { status, stderr, .. } = child.wait_with_output().unwrap();
    (status.code(), String::from_utf8_lossy(&stderr).into_owned())
}

#[test]
fn a_step_runs_on_the_least_loaded_free_node_or_here() {
    let root = scratch("a_step_on_a_node");
    fake_ssh(&root.join("bin"));
    let on = cluster(&root, "cluster", true);
    let port = agents();
    let env_line = "echo \"hosts=$DISTCC_HOSTS jobs=$CARGO_BUILD_JOBS\"; exit 3";

    // The least loaded node, its status, its output and its environment.
    let child = start(
        &root,
        &on,
        port,
        &[
            "--node-least",
            "8G",
            "--node-memory",
            "6G",
            "--log",
            "env.log",
        ],
        &["sh", "-c", env_line],
    );
    let (code, said) = finish(child);
    assert_eq!(code, Some(3), "{said}");
    assert!(said.contains("on node-b (127.0.0.7)"), "{said}");
    let log = fs::read_to_string(root.join("env.log")).unwrap();
    assert!(
        log.contains("hosts=127.0.0.6/16,lzo localhost/16 jobs=2"),
        "{log}\n{said}"
    );

    // While a step holds node-b, the next takes node-a.
    let first = start(
        &root,
        &on,
        port,
        &["--node-least", "8G", "--log", "first.log"],
        &["sh", "-c", "echo started; sleep 3"],
    );
    let since = Instant::now();
    while !fs::read_to_string(root.join("first.log")).is_ok_and(|l| l.contains("started")) {
        assert!(
            since.elapsed() < Duration::from_secs(30),
            "the first step never started"
        );
        thread::sleep(Duration::from_millis(50));
    }
    let second = start(
        &root,
        &on,
        port,
        &["--node-least", "8G", "--log", "second.log"],
        &["true"],
    );
    let (code, said) = finish(second);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("on node-a (127.0.0.6)"), "{said}");
    let (code, said) = finish(first);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("on node-b (127.0.0.7)"), "{said}");

    // Too little memory on every node: here.
    let child = start(
        &root,
        &on,
        port,
        &["--node-least", "13G", "--log", "big.log"],
        &["true"],
    );
    let (code, said) = finish(child);
    assert_eq!(code, Some(75), "{said}");
    assert!(said.contains("no free node"), "{said}");
    assert!(said.contains("less than 13.0 GiB"), "{said}");
    assert!(said.contains("it runs here"), "{said}");

    // A need above what a node may give (mitcad#4818): capped at the node's
    // cap (85 % of 16 GiB, 13.6 GiB), the nodes left out by that, not by
    // the need, and the line says why.
    let child = start(
        &root,
        &on,
        port,
        &["--node-least", "20G", "--log", "capped.log"],
        &["true"],
    );
    let (code, said) = finish(child);
    assert_eq!(code, Some(75), "{said}");
    assert!(
        said.contains("its need of 20.0 GiB available is more than a node may give (13.6 GiB)"),
        "{said}"
    );
    assert!(said.contains("less than 13.6 GiB"), "{said}");
    assert!(!said.contains("less than 20.0 GiB"), "{said}");
    assert!(
        said.contains("its need: 20.0 GiB available, capped at 13.6 GiB"),
        "{said}"
    );

    // With a wait (mitcad#4759): it waits for a node that long, then runs
    // here, the reason logged.
    let since = Instant::now();
    let child = start(
        &root,
        &on,
        port,
        &[
            "--node-least",
            "20G",
            "--node-wait",
            "2",
            "--log",
            "wait.log",
        ],
        &["true"],
    );
    let (code, said) = finish(child);
    assert_eq!(code, Some(75), "{said}");
    assert!(since.elapsed() >= Duration::from_secs(2), "{said}");
    assert!(said.contains("it waits for one up to 2 s"), "{said}");
    assert!(said.contains("no free node within 2 s"), "{said}");
    assert!(said.contains("less than 13.6 GiB"), "{said}");

    // The node lost (ssh 255): here.
    fs::write(root.join("bin/ssh.lost-127.0.0.7"), "").unwrap();
    let child = start(
        &root,
        &on,
        port,
        &["--node-least", "8G", "--log", "lost.log"],
        &["true"],
    );
    let (code, said) = finish(child);
    assert_eq!(code, Some(75), "{said}");
    assert!(said.contains("node-b was lost"), "{said}");
    assert!(said.contains("ssh exit 255"), "{said}");

    // The switch off: here, without asking a node.
    let off = cluster(&root, "off", false);
    let child = start(&root, &off, port, &["--log", "off.log"], &["true"]);
    let (code, said) = finish(child);
    assert_eq!(code, Some(75), "{said}");
    assert!(said.contains("the cluster's switch is off"), "{said}");
    fs::remove_dir_all(&root).unwrap();
}

/// The cluster's test queue, stopped when this goes.
struct Queue(Child);

impl Drop for Queue {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_step_takes_the_node_the_test_queue_gives_it() {
    // mitcad#4759: through the queue (`--queue`), which asks the same fake
    // agents, the step's claim (8G less the reserve of 2G) is held on a node
    // that has the room, and the step runs there with its lock.
    let root = scratch("a_step_through_the_queue");
    fake_ssh(&root.join("bin"));
    let on = cluster(&root, "cluster", true);
    let port = agents();
    let socket = std::env::temp_dir().join(format!("mitcad-tq-step-{}.sock", std::process::id()));
    let service = Queue(
        Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"))
            .arg("--serve")
            .arg("--cluster")
            .arg(&on)
            .arg("--queue-socket")
            .arg(&socket)
            .arg("--queue-state")
            .arg(root.join("queue.json"))
            .env("MITCAD_CLUSTER_AGENT_PORT", port.to_string())
            .env_remove("MITCAD_CLUSTER")
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let since = Instant::now();
    while mitcad_testrun::queue::ping(&socket).is_err() {
        assert!(
            since.elapsed() < Duration::from_secs(30),
            "the queue does not answer"
        );
        thread::sleep(Duration::from_millis(100));
    }
    let socket_arg = socket.to_string_lossy().into_owned();
    let child = start(
        &root,
        &on,
        port,
        &[
            "--queue",
            "--queue-socket",
            &socket_arg,
            "--queue-check",
            "check-a",
            "--node-least",
            "8G",
            "--node-wait",
            "60",
            "--log",
            "corpus.log",
        ],
        &["sh", "-c", "echo ran; exit 4"],
    );
    let (code, said) = finish(child);
    assert_eq!(code, Some(4), "{said}");
    assert!(
        said.contains("as corpus-step of the check check-a"),
        "{said}"
    );
    assert!(said.contains("until one has 6.0 GiB for it"), "{said}");
    assert!(said.contains("given by the test queue"), "{said}");
    let log = fs::read_to_string(root.join("corpus.log")).unwrap();
    assert!(log.contains("ran"), "{log}\n{said}");
    // It said done: the queue holds nothing for it any more.
    let state = mitcad_testrun::queue::exchange(&socket, &mitcad_testrun::queue::Request::State)
        .unwrap()
        .state
        .unwrap();
    assert_eq!(state["checks"].as_array().map(Vec::len), Some(0), "{state}");
    drop(service);
    let _ = fs::remove_file(&socket);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_step_leaves_a_queue_that_holds_no_node_for_it() {
    // mitcad#4759, bundle-dev-866: the queue's program was built before
    // mitcad#4054 and knew no node-only entry; it gave the corpus step a
    // node without the room for its claim and held nothing for it there.
    // A queue of this test answers as such a build does (no rules, no
    // kinds) and gives every entry the busy node-a: the step leaves it and
    // the agents decide (the least loaded node-b).
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixListener;
    let root = scratch("a_step_beside_an_old_queue");
    fake_ssh(&root.join("bin"));
    let on = cluster(&root, "cluster", true);
    let port = agents();
    let socket = std::env::temp_dir().join(format!("mitcad-tq-old-{}.sock", std::process::id()));
    let _ = fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                continue;
            };
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).is_err() {
                continue;
            }
            let mut writer = &stream;
            let _ = writeln!(
                writer,
                r#"{{"format":1,"start":[{{"name":"corpus","host":"node-a"}}],"note":"an old queue"}}"#
            );
        }
    });
    let socket_arg = socket.to_string_lossy().into_owned();
    let child = start(
        &root,
        &on,
        port,
        &[
            "--queue",
            "--queue-socket",
            &socket_arg,
            "--queue-check",
            "check-a",
            "--node-least",
            "8G",
            "--node-wait",
            "60",
            "--log",
            "corpus.log",
        ],
        &["sh", "-c", "echo ran; exit 5"],
    );
    let (code, said) = finish(child);
    assert_eq!(code, Some(5), "{said}");
    assert!(said.contains("holds no node for a step"), "{said}");
    assert!(said.contains("on node-b (127.0.0.7)"), "{said}");
    assert!(!said.contains("given by the test queue"), "{said}");
    let log = fs::read_to_string(root.join("corpus.log")).unwrap();
    assert!(log.contains("ran"), "{log}\n{said}");
    let _ = fs::remove_file(&socket);
    fs::remove_dir_all(&root).unwrap();
}
