#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Runs clippy over all crates of a workspace and fails on any lint.

    python3 -I tools/clippy-all.py core/Cargo.toml

The step `clippy` of tools/check-all.sh (docs/development.md, "The check
script"). `cargo clippy -- -D warnings` ends a crate at its first lint and
leaves out every crate that needs it, so each run told the places of one
layer of crates only. Here a lint is a warning while cargo runs
(`--cap-lints warn`, also for the lints that deny by default or in the code),
so that the crates behind it are checked too, and the exit status is 101
afterwards when there was one.

What fails is what `-D warnings` stops at: each lint in a crate of the
workspace, new or told again by cargo for a crate that it did not compile. It
is printed as an error (`error: <text>`, below it ` --> <file>:<line>:<column>`),
once, though the library and its tests both have it. Everything else is
printed as it comes and does not fail by itself: cargo's own notes, the
warnings of a path dependency outside the workspace (clippy's options do not
reach it) and the lints in EXEMPT. An error of the compiler, or any other end
of cargo, gives cargo's exit status.

All of it goes to stdout in whole lines, also what `cargo clippy` writes to stderr:
cargo writes a line of its progress in parts, and a finding must not come
between them.
"""

import json
import re
import subprocess
import sys
import threading

# The lints that rustc leaves out of the group `warnings`.
EXEMPT = {"forbidden_lint_groups", "linker_info", "linker_messages"}


def finding(message, package, members):
    """Whether -D warnings would make an error of this message."""
    code = (message.get("code") or {}).get("code")
    return message["level"] == "warning" and code is not None and code not in EXEMPT and package in members

TELLING = threading.Lock()


def tell(text):
    """Writes text and ends its last line; nothing comes inside it."""
    with TELLING:
        sys.stdout.write(text if text.endswith("\n") else text + "\n")
        sys.stdout.flush()


def tell_lines(stream):
    """Tells each line once it is whole. A failure closes the stream, so that cargo does not wait for a reader."""
    with stream:
        for line in stream:
            tell(line)


def main():
    if len(sys.argv) != 2:
        print("usage: clippy-all.py <the workspace's Cargo.toml>", file=sys.stderr)
        return 2
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    manifest = ["--manifest-path", sys.argv[1]]
    metadata = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1", *manifest],
                              stdout=subprocess.PIPE, encoding="utf-8")
    if metadata.returncode != 0:
        return metadata.returncode if metadata.returncode > 0 else 128 - metadata.returncode
    members = set(json.loads(metadata.stdout)["workspace_members"])
    found, packages, told = 0, set(), set()
    with subprocess.Popen(["cargo", "clippy", *manifest, "--all-targets", "--keep-going", "--message-format", "json",
                           "--", "--cap-lints", "warn"],
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8", errors="replace") as cargo:
        progress = threading.Thread(target=tell_lines, args=(cargo.stderr,), daemon=True)
        progress.start()
        for line in cargo.stdout:
            if not line.startswith("{"):
                tell(line)
                continue
            record = json.loads(line)
            if record["reason"] != "compiler-message":
                continue
            message, package = record["message"], record["package_id"]
            text = message.get("rendered") or f"{message['level']}: {message['message']}\n"
            # rustc's count at a crate's end; cargo prints its own.
            if not message["spans"] and re.match(r"aborting due to |\d+ warnings? emitted", message["message"]):
                continue
            if finding(message, package, members):
                packages.add(package)
                text = re.sub(r"\Awarning\b", "error", text)
                found += text not in told
            if text not in told:
                told.add(text)
                tell(text if text.endswith("\n\n") else text + "\n")
        progress.join()
    if found:
        tell(f"clippy: {found} finding(s) in {len(packages)} crate(s)")
    if cargo.returncode != 0:
        return cargo.returncode if cargo.returncode > 0 else 128 - cargo.returncode
    return 101 if found else 0


if __name__ == "__main__":
    sys.exit(main())
