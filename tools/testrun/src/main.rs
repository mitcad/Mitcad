// SPDX-License-Identifier: MIT
//! `mitcad-testrun`: the test runner over ctest (README.md).

use std::process::ExitCode;

#[cfg(unix)]
use mitcad_testrun::disk_load;
use mitcad_testrun::options::{self, USAGE};
use mitcad_testrun::runner::Runner;
use mitcad_testrun::{cluster, concurrency, crash, queue, remote, step_node};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    // The test library's call for a crash's backtraces (mitcad#5742).
    if args.first().map(String::as_str) == Some(crash::COMMAND) {
        return ExitCode::from(crash::command(&args[1..]));
    }
    // The crash self-test's child, which crashes on purpose (mitcad#5782).
    if args.first().map(String::as_str) == Some(crash::ON_PURPOSE) {
        return ExitCode::from(crash::on_purpose(&args[1..]));
    }
    let options = match options::parse(&args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("mitcad-testrun: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    // A cluster node's side of a test the runner started there, a command
    // to run on a node, or the nodes that take work now (mitcad#2843).
    if options.node_exec {
        return ExitCode::from(remote::node_exec());
    }
    if let (Some(address), Some(log)) = (&options.on_node, &options.log) {
        let limit = options.time_limit;
        return ExitCode::from(remote::on_node(address, log, limit, &options.command));
    }
    if options.cluster_nodes {
        print!("{}", cluster::nodes_command(&options));
        return ExitCode::SUCCESS;
    }
    // A heavy step of the check script on a free node (mitcad#2995).
    if options.step_on_node {
        return ExitCode::from(step_node::command(&options));
    }
    // The cluster's test queue (mitcad#2906): the service, whether it
    // answers, and the check script's UI entries.
    if options.serve {
        // What loads the file server's disks while they hold the checks up
        // (mitcad#7575).
        #[cfg(unix)]
        disk_load::start(&options);
        return ExitCode::from(queue::serve(&options));
    }
    if options.queue_ping {
        return ExitCode::from(queue::ping_command(&options));
    }
    if options.queue_install {
        return ExitCode::from(queue::install_command(&options));
    }
    if options.queue_ui.is_some() || options.queue_done {
        return ExitCode::from(queue::ui_command(&options));
    }
    // The UI entries at once, the learnt rooms, or check-all's UI runs to
    // learn the rooms from.
    if options.ui_cap || options.ui_rooms || options.record_ui.is_some() {
        return match concurrency::command(&options) {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("mitcad-testrun: {message}");
                ExitCode::from(2)
            }
        };
    }
    let mut runner = match Runner::prepare(&options) {
        Ok(runner) => runner,
        Err(message) => {
            eprintln!("mitcad-testrun: {message}");
            return ExitCode::from(2);
        }
    };
    if options.memory_need {
        print!("{}", runner.memory_need());
        return ExitCode::SUCCESS;
    }
    if options.dry_run {
        print!("{}", runner.dry_run());
        return ExitCode::SUCCESS;
    }
    let status = runner.run();
    ExitCode::from(u8::try_from(status).unwrap_or(1))
}
