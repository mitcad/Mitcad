# SPDX-License-Identifier: MIT
"""Serialize Python-launched applications that use the macOS desktop."""
from contextlib import contextmanager
import filecmp
import os
from pathlib import Path
import shutil
import subprocess
import sys


def offscreen(env):
    return (env.get("MITCAD_TEST_HEADLESS") == "1"
            and env.get("QT_QPA_PLATFORM", "").partition(":")[0] == "offscreen")


def headless_executable(app, work, env):
    if sys.platform != "darwin" or not offscreen(env):
        return app

    # Launch outside the .app so AppKit starts with no bundle to activate.
    # Match ui-macos-lib.sh's relative resource and library layout.
    app_dir = Path(app).resolve().parent
    standalone = work / "headless"
    executable = standalone / "MacOS" / "mitcad-headless"
    executable.parent.mkdir(parents=True)
    for name in ("mitcad-render", "mitcad-mcp-launcher", "mitcad-updater"):
        sibling = app_dir / name
        if sibling.exists():
            (executable.parent / name).symlink_to(sibling)
    for name in ("Resources", "Frameworks", "PlugIns", "XPCServices"):
        sibling = app_dir.parent / name
        if sibling.is_dir():
            (standalone / name).symlink_to(sibling, target_is_directory=True)
    # The MCP bridge the bundled application finds (installedBridge in
    # app/mcp/AssistantSetup.cpp): beside it when installed, the build
    # tree's tools/cli otherwise. The copy finds the same one beside itself.
    for bridge in (app_dir / "mitcad-cli", app_dir / ".." / "tools" / "cli" / "mitcad-cli",
                   app_dir / ".." / ".." / ".." / ".." / "tools" / "cli" / "mitcad-cli"):
        if bridge.is_file():
            (executable.parent / "mitcad-cli").symlink_to(bridge.resolve())
            break
    clone = subprocess.run(["/bin/cp", "-c", app, executable], stderr=subprocess.DEVNULL)
    if clone.returncode != 0:
        shutil.copy2(app, executable)
    if not filecmp.cmp(app, executable, shallow=False):
        raise RuntimeError("Standalone headless executable differs from the application")
    return str(executable)


@contextmanager
def gui_lock(env=None):
    environment = os.environ if env is None else env
    if sys.platform != "darwin" or offscreen(environment):
        yield {}
        return
    import fcntl

    directory = Path.home() / ".mitcad"
    directory.mkdir(exist_ok=True)
    descriptor = os.open(directory / "macos-ui.lock", os.O_RDWR | os.O_CREAT, 0o600)
    try:
        # Wait before the caller starts the application timeout. The app
        # inherits the same open description, retaining ownership even if
        # its Python harness is killed. Never unlink or explicitly unlock:
        # close releases ownership only when the last inheritor has ended.
        fcntl.flock(descriptor, fcntl.LOCK_EX)
        yield {"pass_fds": (descriptor,)}
    finally:
        os.close(descriptor)


def run_gui(command, **kwargs):
    with gui_lock(kwargs.get("env")) as options:
        if "pass_fds" in options:
            options["pass_fds"] = (*kwargs.pop("pass_fds", ()), *options["pass_fds"])
        return subprocess.run(command, **kwargs, **options)
