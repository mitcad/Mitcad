# SPDX-License-Identifier: MIT
"""Where a test's time in a session of `mitcad-cli mcp` goes (W-785).

A test that takes three times its processor time waits, and its whole time
does not say for what. `TimedServer` is the client of mcp_client.py that also
prints, when the session ends, passed or not:

    time  on <file system>, load <load> on <count> processors
    time  part         clock  processor  for a processor  for the disk  read faults  own work
    time  start of Python
    time  start of mitcad-cli
    time  <each part the test names with `part`>
    time  closing
    time  read from the disk by the session: <MB> MB
    time  command      times  clock  the first  longest of rest
    time  <each tool with its command or query, from 0.05 s on>

The clock and the waits are in seconds. `processor` is the server's processor
time, all its threads, so it may be more than the clock; `for a processor` the
longest that one of its threads stood in a processor's queue, of those that
still live when the part ends, so the whole wait may be longer; `for the disk`
the time in which a process of the test's own scope waited for a read or a
write; `read faults` the pages of programs, libraries and mapped files that
were not in memory when they were touched, each a wait of its own; `own work`
the clock between the server's answers and the next requests, which is the
test's Python. A first command far longer than the rest of its kind, with read
faults, is a program that is read from the disk while it runs. The file
system and the load tell a run on the server from one on a node, and a full
machine from a calm one; the load is the mean of the last minute, so in the
first seconds of a run it is too low. What the system does not tell is a "-"
(outside Linux all but the clock).
"""

import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "mcp-eval"))

from mcp_client import Server  # noqa: E402


def _read(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as file:
            return file.read()
    except OSError:
        return ""


def _stat(pid):
    """The fields of /proc/<pid>/stat from the third on, or []."""
    return _read(f"/proc/{pid}/stat").rpartition(")")[2].split()


def _since_start():
    """How long this process has run, None where the system does not tell."""
    fields = _stat("self")
    if len(fields) < 20:
        return None
    return time.clock_gettime(time.CLOCK_BOOTTIME) - int(fields[19]) / os.sysconf("SC_CLK_TCK")


def _disk_wait_file():
    """The io.pressure of the scope that the test alone is in, or None."""
    for line in _read("/proc/self/cgroup").splitlines():
        if line.startswith("0::") and line.endswith(".scope"):
            return f"/sys/fs/cgroup{line[3:]}/io.pressure"
    return None


def _machine(path):
    """The file system that holds `path` and the load, "-" where not told."""
    kind = ""
    if sys.platform == "linux":
        told = subprocess.run(["stat", "-f", "-c", "%T", path], capture_output=True, text=True, check=False)
        kind = told.stdout.strip()
    load = _read("/proc/loadavg").split()
    return f"on {kind or '-'}, load {load[0] if load else '-'} on {os.cpu_count()} processors"


def _megabytes_read():
    """What this process and those it has waited for had fetched from the
    disk, or None. mitcad-cli's own file is closed to others: it makes itself
    non-dumpable (tools/cli/main.cpp)."""
    for line in _read("/proc/self/io").splitlines():
        if line.startswith("read_bytes: "):
            return int(line.split()[1]) / 1e6
    return None


class _Used:
    """What a process has used and waited for until now."""

    def __init__(self, pid, disk_file):
        self.at = time.monotonic()
        fields = _stat(pid)
        known = len(fields) > 12
        self.faults = int(fields[9]) if known else None
        self.processor = (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK") if known else None
        self.queues = {}
        try:
            threads = os.listdir(f"/proc/{pid}/task")
        except OSError:
            threads = []
        for thread in threads:
            times = _read(f"/proc/{pid}/task/{thread}/schedstat").split()
            if len(times) == 3:
                self.queues[thread] = int(times[1]) / 1e9
        self.disk = None
        for line in _read(disk_file).splitlines() if disk_file else []:
            if line.startswith("some "):
                self.disk = int(line.rpartition("total=")[2]) / 1e6

    def since(self, before):
        """(clock, processor, longest queue, disk, faults) between the two."""
        def less(now, then):
            return None if now is None or then is None else now - then
        queue = max((wait - before.queues.get(thread, 0.0) for thread, wait in self.queues.items()), default=None)
        return (self.at - before.at, less(self.processor, before.processor), queue,
                less(self.disk, before.disk), less(self.faults, before.faults))


def _seconds(value):
    return "-" if value is None else f"{value:.2f}"


class TimedServer(Server):
    """`Server`, with the times of its session printed at the end."""

    def __init__(self, cli, workspace, timeout=120):
        self._python = _since_start()
        self._machine = _machine(cli)
        self._megabytes = _megabytes_read()
        self._disk_file = _disk_wait_file()
        self._commands = {}
        self._parts = []
        self._name = "start of mitcad-cli"
        self._asked = 0.0
        self._printed = False
        # The server's process does not exist yet: it begins with nothing used.
        self._before = _Used("none", self._disk_file)
        self._before.processor, self._before.faults = 0.0, 0
        super().__init__(cli, workspace, timeout)
        self._end_part()
        self._name = None

    def request(self, method, params=None):
        inner = (params or {}).get("arguments", {})
        inner = inner.get("command", inner.get("query", {}))
        kind = inner.get("cmd", inner.get("query", "")) if isinstance(inner, dict) else ""
        name = " ".join(word for word in ((params or {}).get("name", method), kind) if word)
        began = time.monotonic()
        try:
            return super().request(method, params)
        finally:
            took = time.monotonic() - began
            self._asked += took
            self._commands.setdefault(name, []).append(took)

    def _end_part(self):
        now = _Used(self.process.pid, self._disk_file)
        used = now.since(self._before)
        own = None if self._name == "start of mitcad-cli" else used[0] - self._asked
        self._parts.append((self._name, used, own))
        self._before, self._asked = now, 0.0

    def part(self, name):
        """What follows, until the next call or the end, is this part."""
        if self._name:
            self._end_part()
        self._name = name

    def close(self):
        if self._printed:
            super().close()
            return
        self._printed = True
        self.part(None)
        began = time.monotonic()
        super().close()
        self._print(time.monotonic() - began)

    def _print(self, closing):
        def row(name, *cells):
            print(f"time  {name:<50}" + "".join(f"{cell:>17}" for cell in cells))
        print(f"time  {self._machine}")
        row("part", "clock", "processor", "for a processor", "for the disk", "read faults", "own work")
        row("start of Python", _seconds(self._python), *["-"] * 5)
        for name, (clock, processor, queue, disk, faults), own in self._parts:
            row(name, _seconds(clock), _seconds(processor), _seconds(queue), _seconds(disk),
                "-" if faults is None else faults, _seconds(own))
        row("closing", _seconds(closing), *["-"] * 5)
        read = _megabytes_read()
        if read is not None and self._megabytes is not None:
            print(f"time  read from the disk by the session: {read - self._megabytes:.1f} MB")
        row("command", "times", "clock", "the first", "longest of rest")
        for name, times in sorted(self._commands.items(), key=lambda item: -sum(item[1])):
            if sum(times) >= 0.05:
                row(name, len(times), _seconds(sum(times)), _seconds(times[0]), _seconds(max(times[1:], default=None)))
