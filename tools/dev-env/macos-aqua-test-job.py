#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Run a native test runner as a one-shot job in this user's Aqua session."""

import json
import os
from pathlib import Path
import plistlib
import signal
import socket
import subprocess
import sys
import tempfile
import uuid


LAUNCHCTL = "/bin/launchctl"


def run_worker(directory):
    with socket.socket(socket.AF_UNIX) as connection:
        connection.connect(str(directory / "job.sock"))
        with connection.makefile("rb") as request:
            settings = json.loads(request.readline())
        with (directory / "tests.log").open("ab", buffering=0) as output:
            process = subprocess.run(
                settings["command"], cwd=settings["directory"], env=settings["environment"],
                stdout=output, stderr=subprocess.STDOUT, check=False,
            )
        code = process.returncode
        connection.sendall(str(code if code >= 0 else 128 - code).encode("ascii"))


def forward_test_log(connection, output):
    result = bytearray()
    connection.settimeout(0.25)
    while True:
        sys.stdout.buffer.write(output.read())
        sys.stdout.buffer.flush()
        try:
            data = connection.recv(16)
        except socket.timeout:
            continue
        if not data:
            sys.stdout.buffer.write(output.read())
            sys.stdout.buffer.flush()
            if not result.isdigit() or not 0 <= int(result) <= 255:
                raise RuntimeError("The Aqua test job exited without a valid result")
            return int(result)
        result.extend(data)


def run_in_aqua(command, directory):
    label = "org.mitcad.native-tests." + uuid.uuid4().hex
    domain = f"gui/{os.getuid()}"
    config = directory / "job.plist"
    with config.open("wb") as stream:
        plistlib.dump({
            "Label": label,
            "ProgramArguments": [sys.executable, "-I", str(Path(__file__).resolve()), "--worker", str(directory)],
            "RunAtLoad": True,
            "KeepAlive": False,
            "LimitLoadToSessionType": "Aqua",
            "StandardErrorPath": str(directory / "worker-error.log"),
        }, stream)
    log = directory / "tests.log"
    log.touch()
    with socket.socket(socket.AF_UNIX) as listener:
        listener.bind(str(directory / "job.sock"))
        listener.listen(1)
        listener.settimeout(30)
        subprocess.run([LAUNCHCTL, "bootstrap", domain, str(config)], check=True)
        try:
            connection, _ = listener.accept()
            with connection, log.open("rb") as output:
                # The child needs the exact test environment, including data
                # paths. Transfer it over a private socket instead of the plist.
                settings = dict(command=command, directory=os.getcwd(), environment=dict(os.environ))
                connection.sendall(json.dumps(settings).encode("utf-8") + b"\n")
                return forward_test_log(connection, output)
        finally:
            cleanup = subprocess.run([LAUNCHCTL, "bootout", f"{domain}/{label}"], check=False)
            if cleanup.returncode:
                print(f"macOS Aqua test job: could not unload {label}", file=sys.stderr)
            errors = directory / "worker-error.log"
            if errors.is_file():
                sys.stderr.write(errors.read_text(errors="replace"))


def terminate(signum, _frame):
    raise SystemExit(128 + signum)


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--worker":
        run_worker(Path(sys.argv[2]))
    else:
        signal.signal(signal.SIGTERM, terminate)
        try:
            with tempfile.TemporaryDirectory(prefix="mitcad-aqua-") as work:
                sys.exit(run_in_aqua(sys.argv[1:], Path(work)))
        except (OSError, RuntimeError, subprocess.CalledProcessError) as error:
            sys.exit(f"macOS Aqua test job: {error}")
