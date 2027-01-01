# SPDX-License-Identifier: MIT
# check-all sources: app/mcp app/framework/TestDriver app/MainWindowMcp core/mcp core/ffi core/ffi-kernel core/ffi-queries core/ffi-commands core/ffi-parts core/ffi-imports tools/cli
"""Drive the real setup dialog using private homes and a compiled client stub.

  ui-assistant-setup-test.py [--docked-cli-only] <app> <cli> <stub> <output> [PATH prefix]

Every registration mode runs in both layouts, as the ctests
app.ui-*-assistant-setup run them; with --docked-cli-only (the run inside
tools/ui-mcp-test.sh) the Docked layout runs the mode cli alone.
"""
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile

# python3 -I (the Linux wrappers) leaves this script's folder off the
# path; ui_macos_lock lives beside it.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ui_macos_lock import headless_executable, run_gui
from ui_own_folders import own_folders


def main():
    arguments = sys.argv[1:]
    docked_cli_only = arguments[:1] == ["--docked-cli-only"]
    if docked_cli_only:
        arguments.pop(0)
    app, cli, stub, output = arguments[:4]
    path = arguments[4] if len(arguments) > 4 else None
    out = Path(output).resolve()
    out.mkdir(parents=True, exist_ok=True)
    # The macOS runs are headless (cmake/MacTestScheduling.cmake) and,
    # without the Aqua lock, beside the desktop UI tests. The bundled
    # executable starts with AppKit's Regular policy and was already active
    # when main prohibited activation ("policy=2 active=1" in file-floating,
    # the 0.79.0 and 0.80.0 release runs). Every launch, the window test's
    # too, runs a byte-identical copy outside the .app, as selection-owners
    # and ui-macos-lib.sh do; elsewhere the application itself.
    with tempfile.TemporaryDirectory(prefix="headless-", dir=out) as standalone:
        run(headless_executable(app, Path(standalone), os.environ), cli, stub, out, path, docked_cli_only)


def run(app, cli, stub, out, path, docked_cli_only):
    spec = importlib.util.spec_from_file_location("mcp_windows", Path(__file__).with_name("ui-mcp-window-test.py"))
    windows = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(windows)
    windows.run(app, cli, out / "windows", path)
    for mode in ("file", "cli", "cli-fail", "cli-corrupt", "cli-concurrent"):
        for chrome in ("floating",) if docked_cli_only and mode != "cli" else ("floating", "docked"):
            name = mode + "-" + chrome
            with tempfile.TemporaryDirectory(prefix=name + "-", dir=out) as temporary:
                work = Path(temporary)
                env = dict(os.environ)
                if path is not None:
                    env["PATH"] = path + os.pathsep + env.get("PATH", "")
                for key in ("MITCAD_TEST_ASSISTANT_FAIL", "MITCAD_TEST_ASSISTANT_CORRUPT", "MITCAD_TEST_ASSISTANT_CONCURRENT"):
                    env.pop(key, None)
                for variable in ("MITCAD_SETTINGS_DIR", "MITCAD_AUTOSAVE_DIR", "MITCAD_PROJECTS_DIR",
                                 "MITCAD_THUMBNAIL_DIR", "MITCAD_CRASH_DIR", "MITCAD_MCP_DISCOVERY_DIR"):
                    env[variable] = str(work / variable.lower())
                own_folders(env, work, out)
                home = work / "codex user's settings"
                home.mkdir()
                original = "# Keep the user's comment\nmodel = 'unchanged'\n"
                # Bytes as written: text mode turns the line ends into CRLF on Windows,
                # and the driver compares the file with this LF text.
                (home / "config.toml").write_bytes(original.encode("utf-8"))
                original_claude = {"keep": "unchanged", "mcpServers": {"mitcad": {"command": "old-bridge", "args": []}}}
                (work / "claude.json").write_text(json.dumps(original_claude) + "\n", encoding="utf-8")
                managed = work / "managed"
                managed.mkdir()
                (managed / "config.toml").write_bytes(original.encode("utf-8"))
                (managed / "requirements.toml").write_text("# Managed configuration\n", encoding="utf-8")
                clients = work / "clients"
                clients.mkdir()
                if mode != "file":
                    executable = clients / ("codex.exe" if os.name == "nt" else "codex")
                    shutil.copy2(stub, executable)
                    executable.chmod(0o755)
                env.update(CODEX_HOME=str(home), MITCAD_ASSISTANT_TEST_WORK=str(work),
                    MITCAD_TEST_ASSISTANT_EXECUTABLES=str(clients), MITCAD_TEST_ASSISTANT_BUNDLE_OPEN="capture",
                    MITCAD_TEST_ASSISTANT_STUB=str(Path(stub).resolve()),
                    MITCAD_RESULT_STORE="off", MITCAD_START_PAGE="0", MITCAD_NEW_DESIGN_VIEW="0", MITCAD_LANGUAGE="en", MITCAD_NO_UPDATE_CHECK="1",
                    QT_FORCE_STDERR_LOGGING="1")
                if mode == "cli-fail": env["MITCAD_TEST_ASSISTANT_FAIL"] = "1"
                if mode == "cli-corrupt": env["MITCAD_TEST_ASSISTANT_CORRUPT"] = "1"
                if mode == "cli-concurrent": env["MITCAD_TEST_ASSISTANT_CONCURRENT"] = "1"
                script = ["wait-idle", "expect-model-bodies 0 0", "command help.connect_assistant",
                    "focus-dialog '^Connect AI Assistant$'", "expect-assistant-setup codex",
                    "expect-assistant-setup other", "expect-assistant-setup disconnect-other",
                    "expect-assistant-setup folder",
                    "expect-assistant-setup missing-claude",
                    # Found in the isolated home's .local/bin, outside PATH (mitcad#956).
                    "expect-assistant-setup local-bin", "expect-assistant-setup claude"]
                reconnect = mode == "file" and chrome == "floating"
                if reconnect:
                    script.extend(["expect-assistant-setup reconnect-start",
                        "expect-assistant-setup reconnect-disconnect",
                        "button '^Close$'", "expect-dialog-gone '^Connect AI Assistant$'", "focus-main",
                        "click-logged 'Agent indicator at'", "focus-dialog '^Connect AI Assistant$'",
                        "expect-assistant-setup reconnect-line", "expect-assistant-setup reconnect-again",
                        "expect-assistant-setup reconnect-eof",
                        # The assistant menu's checkmarks (mitcad#1299): a connected
                        # client's row unchecked disconnects and blocks it (its
                        # reconnect refused, "· 1 blocked"); checked again, it connects.
                        "expect-assistant-setup indicator-client",
                        "agent-menu 'Claude Code' off",
                        "wait-log 'Agent indicator: Claude Code blocked'",
                        "expect-assistant-setup indicator-blocked",
                        "agent-menu 'Claude Code' on",
                        "wait-log 'Agent indicator: Claude Code allowed'",
                        "expect-assistant-setup indicator-allowed",
                        # A local Codex session after setup connects, and its
                        # end says how to start a new one (mitcad#2823).
                        "expect-assistant-setup codex-session"])
                if sys.platform == "win32":
                    # A Microsoft Store Claude Desktop without a .mcpb handler (mitcad#763).
                    script.append("expect-assistant-setup packaged-claude")
                if sys.platform in ("darwin", "win32"):
                    script.append("expect-assistant-setup bundle")
                script.extend(["expect-assistant-setup blocked",
                    "button '^Close$'", "expect-dialog-gone '^Connect AI Assistant$'",
                    "focus-main", "expect-model-bodies 0 0"])
                source = work / "setup.mitcad-ui"
                source.write_text("\n".join(script) + "\n", encoding="utf-8")
                env["MITCAD_TEST_INPUT"] = str(source)
                log_path = out / (name + ".log")
                with log_path.open("wb") as log:
                    arguments = [app, "--ui=qt", "--chrome=" + chrome, "--no-recovery"]
                    if not reconnect:
                        arguments.append("--no-mcp")
                    result = run_gui(arguments,
                        env=env, stdout=log, stderr=subprocess.STDOUT, timeout=120)
                text = log_path.read_text(encoding="utf-8", errors="replace")
                if result.returncode or "TestDriver: done" not in text or any(line.startswith("TestDriver: FAIL") for line in text.splitlines()):
                    raise RuntimeError(name + " setup UI failed; see " + str(log_path))
                if mode != "file":
                    argv = json.loads((work / "registration-argv.json").read_text(encoding="utf-8"))
                    if argv[:4] != ["mcp", "add", "mitcad-desktop", "--"] or argv[-2:] != ["mcp", "--connect"]:
                        raise RuntimeError("client received incorrect structured arguments")
                if (managed / "config.toml").read_text(encoding="utf-8") != original:
                    raise RuntimeError("managed configuration was changed")
                claude_argv = json.loads((work / "claude-registration-argv.json").read_text(encoding="utf-8"))
                if claude_argv[:6] != ["mcp", "add", "--scope", "user", "mitcad", "--"] or claude_argv[-2:] != ["mcp", "--connect"]:
                    raise RuntimeError("Claude client received incorrect user-scope arguments")
                claude_config = json.loads((work / "claude.json").read_text(encoding="utf-8"))
                if claude_config.get("keep") != "unchanged":
                    raise RuntimeError("Claude registration changed unrelated configuration")
                if mode in ("cli-fail", "cli-corrupt", "cli-concurrent"):
                    expected = dict(original_claude)
                    if mode == "cli-concurrent": expected["concurrent"] = True
                    if claude_config != expected:
                        raise RuntimeError("rejected Claude registration changed the real configuration")
                elif "mitcad" not in claude_config.get("mcpServers", {}):
                    raise RuntimeError("Claude registration was not applied")
                if sys.platform in ("darwin", "win32"):
                    bundle_path = work / "assistant-setup" / "mitcad-desktop.mcpb"
                    shutil.copy2(bundle_path, out / (name + ".mcpb"))
                    with zipfile.ZipFile(bundle_path) as bundle:
                        manifest = json.loads(bundle.read("manifest.json"))
                        entry = manifest["server"]["entry_point"]
                        executable = bundle.getinfo(entry)
                        if manifest["manifest_version"] != "0.3" or (executable.external_attr >> 16) & 0o111 == 0:
                            raise RuntimeError("bundle launcher metadata is invalid")
                        if manifest["server"]["mcp_config"]["args"][-2:] != ["mcp", "--connect"]:
                            raise RuntimeError("bundle bridge arguments are invalid")
                        if len(bundle.read(entry)) < 100:
                            raise RuntimeError("bundle does not contain the actual compiled launcher")
    print("PASS: assistant setup, private file and CLI homes, rollback, folders and both layouts")


if __name__ == "__main__":
    main()
