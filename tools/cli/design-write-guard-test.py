# SPDX-License-Identifier: MIT
"""mitcad-cli refuses to replace a design open in a running MitCad
(mitcad#5703, GitHub mitcad/Mitcad#1789).

A running MitCad keeps a lock file beside a design it has open
(`.<name>.mitcad-lock`, app/files/DesignOwner.hpp). Here the test process
plays that MitCad: it writes the lock file as the application does, with its
own process id, and the writers of mitcad-cli are run against it. A refusal
is the exit status 6 and leaves the design's bytes, the lock file and the
project's history as they were; --force writes over a running owner only;
a stale lock file (its process gone) is no obstacle and stays as it is; one
that cannot be read refuses the write with --force too; a link to the
design is checked for the file it leads to. A project's design is checked
against its edit lock on the remote (with git), and the headless MCP
server's document_save refuses the open design and saves elsewhere.
mitcad#5718: a refused save into a project leaves no new file in the
project's store, and version restore --author is the session of that
author (the one lock take --author holds the lock for).
tools/ui-design-write-guard-test.sh has a real running MitCad as the owner.

usage: design-write-guard-test.py <mitcad-cli> <work folder> [<git>]
"""

import json
import os
import shutil
import socket
import stat
import subprocess
import sys
import uuid
from pathlib import Path

import test_time_scale

CLI = sys.argv[1]
WORK = Path(sys.argv[2])
GIT = sys.argv[3] if len(sys.argv) > 3 and sys.argv[3] and not sys.argv[3].endswith("NOTFOUND") else None
TIMEOUT = test_time_scale.limit(240)
REFUSED = 6
AUTHOR = "Mitcad Test <test@example.invalid>"

ENV = dict(os.environ)
if GIT:
    ENV["MITCAD_GIT"] = GIT

BLOCK = [
    {"cmd": "sketch.create"},
    {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
    {"cmd": "add_feature", "def": {"type": "extrude",
     "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
     "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
]


def pid_space():
    try:
        return os.readlink("/proc/self/ns/pid").split("/")[-1]
    except OSError:
        return ""


HOST = socket.gethostname()
PID_SPACE = pid_space()
# An id no process has (above every system's largest).
NO_PROCESS = 2147483000


def run(*args, expect=0):
    result = subprocess.run([CLI, *[str(a) for a in args]], capture_output=True, env=ENV, timeout=TIMEOUT)
    out = (result.stdout + result.stderr).decode("utf-8", "replace")
    if expect is None:
        assert result.returncode != 0, f"mitcad-cli {args} should fail:\n{out}"
    else:
        assert result.returncode == expect, f"mitcad-cli {args}: exit {result.returncode}, not {expect}:\n{out}"
    return out


def git(folder, *args):
    subprocess.run([GIT, "-C", str(folder), *args], check=True, capture_output=True, timeout=TIMEOUT)


counter = 0


def script(steps=None):
    """A script of its own each time: a new parameter changes the design."""
    global counter
    counter += 1
    path = WORK / f"step{counter}.json"
    path.write_text(json.dumps((steps or []) + [{"cmd": "add_parameter", "name": f"p{counter}", "value": "1 mm"}]))
    return path


def lock_file(design):
    return design.parent / f".{design.name}.mitcad-lock"


def hold(design, pid=None, computer=None, machine=""):
    """The lock file a MitCad that has `design` open writes, as JSON."""
    owner = {
        "format": "mitcad-design-lock", "version": 1,
        "session": "{" + str(uuid.uuid4()) + "}", "name": "Test", "login": "test",
        "computer": HOST if computer is None else computer, "machine": machine, "boot": "",
        "pid_space": PID_SPACE, "pid": os.getpid() if pid is None else pid, "pid_started": "0",
        "application_version": "0.93.0", "since": "2026-12-19T10:00:00Z", "active": "2026-12-19T10:00:00Z",
    }
    path = lock_file(design)
    path.write_text(json.dumps(owner, indent=4))
    return path.read_bytes()


def let_go(design):
    path = lock_file(design)
    if path.is_dir():
        path.rmdir()
    elif path.exists():
        path.unlink()


def refused(out, design, force_named=True):
    assert "was not written" in out, out
    assert str(design.name) in out, out
    assert "-copy" in out, f"no file to save to instead:\n{out}"
    if force_named:
        assert "--force" in out, out


def unchanged(design, before, owner=None):
    assert design.read_bytes() == before, f"{design} was written"
    if owner is not None:
        assert lock_file(design).read_bytes() == owner, "the lock file was changed"


def standalone():
    folder = WORK / "designs"
    folder.mkdir()
    design = folder / "open.mitcad"
    run("run", script(BLOCK), "--save", design)
    # Nothing holds it: saved over.
    before = design.read_bytes()
    run("run", script(), "--open", design, "--save", design)
    assert design.read_bytes() != before

    # The reported case: open in a running MitCad, run --open F --save F.
    owner = hold(design)
    before = design.read_bytes()
    out = run("run", script(), "--open", design, "--save", design, expect=REFUSED)
    refused(out, design)
    assert "open in MitCad on this computer" in out, out
    unchanged(design, before, owner)

    # Every writer: convert, import --save, a script's save_as_single_body.
    other = folder / "other.mitcad"
    run("run", script(BLOCK), "--save", other)
    refused(run("convert", other, design, expect=REFUSED), design)
    step = WORK / "block.step"
    run("export", other, step)
    refused(run("import", step, "--save", design, expect=REFUSED), design)
    out = run("run", script(BLOCK + [{"cmd": "save_as_single_body", "path": str(design)}]), expect=None)
    assert "was not written" in out, out
    unchanged(design, before, owner)

    # A link to the open design is the design.
    alias = folder / "alias.mitcad"
    try:
        os.symlink(design, alias)
    except (OSError, NotImplementedError):
        alias = None
    if alias is not None:
        refused(run("run", script(), "--save", alias, expect=REFUSED), alias)
        assert alias.is_symlink()
        unchanged(design, before, owner)

    # A lock taken while the command runs (after it opened the design and
    # ran the script, before the save): --answers writes to a pipe that is
    # read only once the lock file is there.
    if hasattr(os, "mkfifo"):
        let_go(design)
        pipe = WORK / "answers.pipe"
        os.mkfifo(pipe)
        process = subprocess.Popen([CLI, "run", str(script()), "--open", str(design), "--save", str(design),
                                    "--answers", str(pipe)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                   env=ENV)
        owner = hold(design)
        with open(pipe, "rb") as answers:
            answers.read()
        out = process.communicate(timeout=TIMEOUT)[0].decode("utf-8", "replace")
        assert process.returncode == REFUSED, f"exit {process.returncode}:\n{out}"
        refused(out, design)
        unchanged(design, before, owner)

    # An unlocked copy is free.
    copy = folder / "copy.mitcad"
    shutil.copyfile(design, copy)
    run("run", script(), "--open", copy, "--save", copy)
    assert copy.read_bytes() != before

    # On another computer: refused all the same.
    owner = hold(design, computer="another-computer", machine="0123456789abcdef")
    out = run("run", script(), "--open", design, "--save", design, expect=REFUSED)
    refused(out, design)
    assert "open in MitCad on another computer" in out, out
    unchanged(design, before, owner)

    # A lock file that cannot be read: refused, --force or not.
    let_go(design)
    lock_file(design).mkdir()
    out = run("run", script(), "--open", design, "--save", design, expect=REFUSED)
    assert "cannot be read" in out, out
    out = run("run", script(), "--open", design, "--save", design, "--force", expect=REFUSED)
    assert "--force does not write over" in out, out
    unchanged(design, before)
    let_go(design)

    # --force writes over a running owner, with a warning; its lock stays.
    owner = hold(design)
    out = run("convert", other, design, "--force")
    assert "warning:" in out and "--force" in out, out
    assert design.read_bytes() != before
    assert lock_file(design).read_bytes() == owner

    # A stale lock file (its MitCad gone) is no obstacle and stays.
    owner = hold(design, pid=NO_PROCESS)
    before = design.read_bytes()
    run("run", script(), "--open", design, "--save", design)
    assert design.read_bytes() != before
    assert lock_file(design).read_bytes() == owner
    let_go(design)

    # Help and exit status name it.
    out = run("--help")
    assert "--force" in out and "6 when a design was not written" in out, out


class Mcp:
    """The headless MCP server, one request at a time."""

    def __init__(self, workspace):
        self.process = subprocess.Popen([CLI, "mcp", "--workspace", str(workspace)], stdin=subprocess.PIPE,
                                        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=ENV)
        self.next = 0
        self.request("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                    "clientInfo": {"name": "mitcad-test", "version": "1"}})
        self.process.stdin.write(b'{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
        self.process.stdin.flush()

    def request(self, method, params):
        self.next += 1
        self.process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.next, "method": method,
                                             "params": params}).encode() + b"\n")
        self.process.stdin.flush()
        answer = json.loads(self.process.stdout.readline())
        assert answer.get("id") == self.next, answer
        return answer

    def tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})["result"]
        return bool(result.get("isError")), result["structuredContent"]

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.process.stdout.close()


def mcp():
    workspace = WORK / "mcp"
    workspace.mkdir()
    design = workspace / "open.mitcad"
    run("run", script(BLOCK), "--save", design)
    owner = hold(design)
    before = design.read_bytes()
    server = Mcp(workspace)
    try:
        error, created = server.tool("document_create", {})
        assert not error, created
        error, answer = server.tool("document_save", {"document": created["document"], "path": "open.mitcad",
                                                      "overwrite": True})
        assert error and "was not written" in answer["error"], answer
        assert "--force" not in answer["error"], answer
        unchanged(design, before, owner)
        # Saved elsewhere: a free path.
        error, answer = server.tool("document_save", {"document": created["document"], "path": "elsewhere.mitcad"})
        assert not error, answer
        assert (workspace / "elsewhere.mitcad").is_file()
    finally:
        server.close()
    let_go(design)


def history_count(design):
    return len(json.loads(run("history", design, "--json"))["versions"])


def store_files(folder):
    """The files of the project's store: B-rep data and drafting chunks."""
    store = folder / ".mitcad"
    return sorted(str(p.relative_to(store)) for sub in ("brep", "drafting") if (store / sub).is_dir()
                  for p in (store / sub).rglob("*") if p.is_file())


def project():
    folder = WORK / "project"
    run("project", "init", folder, "--author", AUTHOR)
    design = folder / "part.mitcad"
    run("run", script(BLOCK), "--save", design)
    run("version", "save", design, "-m", "First", "--author", AUTHOR)
    run("run", script(), "--open", design, "--save", design)
    run("version", "save", design, "-m", "Second", "--author", AUTHOR)
    versions = history_count(design)

    # Open in a running MitCad: neither version show --save nor version
    # restore writes it, nor records anything.
    owner = hold(design)
    before = design.read_bytes()
    stored = store_files(folder)
    refused(run("version", "show", design, "HEAD~1", "--save", design, expect=REFUSED), design)
    refused(run("version", "restore", design, "HEAD~1", "--author", AUTHOR, expect=REFUSED), design)
    # An import's bodies are B-rep data in the project's store: a refused
    # save writes none of it (mitcad#5718).
    step = WORK / "part.step"
    run("export", design, step)
    refused(run("import", step, "--save", design, expect=REFUSED), design)
    unchanged(design, before, owner)
    assert store_files(folder) == stored, f"a refused save left files in the store: {store_files(folder)}"
    assert history_count(design) == versions
    let_go(design)
    run("version", "restore", design, "HEAD~1", "--author", AUTHOR)
    assert history_count(design) == versions + 1

    if not GIT:
        print("project edit locks: skipped (no git)")
        return
    # Edit locks on a remote: someone else's lock refuses the command line's
    # writes (its session is git's configured author's, here another one).
    remote = WORK / "remote.git"
    subprocess.run([GIT, "init", "-q", "--bare", str(remote)], check=True, capture_output=True)
    run("remote", "add", folder, remote, "--author", AUTHOR)
    git(folder, "config", "user.name", "Someone Else")
    git(folder, "config", "user.email", "someone-else@example.invalid")
    run("lock", "take", design, "--author", AUTHOR)
    before = design.read_bytes()
    versions = history_count(design)
    out = run("run", script(), "--open", design, "--save", design, expect=REFUSED)
    assert "someone else holds its edit lock" in out, out
    out = run("run", script(), "--open", design, "--save", design, "--force", expect=REFUSED)
    assert "someone else holds its edit lock" in out, out
    # version restore writes as its --author (mitcad#5718): the session of
    # git's configured author without one, a third person's, and an
    # import's save, are refused, and the store gets no file.
    stored = store_files(folder)
    out = run("version", "restore", design, "HEAD~1", expect=REFUSED)
    assert "edit lock" in out, out
    out = run("version", "restore", design, "HEAD~1", "--author", "Third Person <third@example.invalid>",
              expect=REFUSED)
    assert "edit lock" in out, out
    out = run("import", step, "--save", design, expect=REFUSED)
    assert "someone else holds its edit lock" in out, out
    unchanged(design, before)
    assert store_files(folder) == stored, f"a refused save left files in the store: {store_files(folder)}"
    assert history_count(design) == versions
    # The lock's holder by --author: restored and recorded.
    run("version", "restore", design, "HEAD~1", "--author", AUTHOR)
    assert design.read_bytes() != before
    assert history_count(design) == versions + 1
    # Released, then taken by the command line's own session: written.
    run("lock", "release", design, "--author", AUTHOR)
    run("lock", "take", design)
    run("run", script(), "--open", design, "--save", design)
    assert design.read_bytes() != before
    run("lock", "release", design)


def writable_again(func, path, _error):
    """Clears the read-only flag git gives its object files and retries: on
    Windows a read-only file cannot be removed, so a rerun in the same build
    folder failed emptying the previous run's repositories."""
    os.chmod(path, stat.S_IWRITE | stat.S_IREAD)
    func(path)


def remove_folder(folder):
    if sys.version_info >= (3, 12):
        shutil.rmtree(folder, onexc=writable_again)
    else:
        shutil.rmtree(folder, onerror=writable_again)


def main():
    if WORK.exists():
        remove_folder(WORK)
    WORK.mkdir(parents=True)
    standalone()
    mcp()
    project()
    print("design write guard: ok")


if __name__ == "__main__":
    main()
