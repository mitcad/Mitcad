# SPDX-License-Identifier: MIT
# check-all sources: app/agent app/mcp/ChatGate.hpp app/mcp/LiveServer.cpp app/mcp/EndpointLimits.cpp app/mcp/AgentIndicator.cpp app/mcp/AssistantSetup.cpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/TitleBar.cpp app/tests/chat_test_agent.cpp
# check-all sources: core/mcp/src/chat core/mcp/src/guide.rs core/mcp/guide core/ffi/src/chat.rs tools/cli/mcp.cpp tools/cli/mcp-connect.cpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriverAssistant.cpp
# check-all sources: app/MainWindowComments.cpp app/MainWindowImageReferences.cpp app/framework/TestDriverFiles.cpp
"""The chat panel (mitcad#947) through the real UI, the real live MCP server
and bridge, with a scripted agent instead of Claude Code (no AI).

Runs, each an application of its own with private settings, data,
discovery and chat folders:

  floating  not installed: Install Claude Code opens the setup page; the
            agent copied in meanwhile is found without a restart; not
            signed in: Sign in to Claude runs its own sign-in; the privacy
            notice once; a message that adds two boxes in two calls merges
            into one undo step "AI: ..." that one Ctrl+Z takes back; a
            message with a picture of the view; Save As asks (Allow once)
            and saves; an undo past the message's start asks (Deny) and is
            refused; a user's change during a turn keeps the steps
            separate; Stop ends a running turn; the next message goes on;
            calls in a row are one group row (three calls, one failed, a
            text, two calls: two groups) that opens to their rows
  reopen    the saved design opened again shows its conversation, its
            calls grouped as before, and the agent resumes its session
  replaced  the same design once Claude Code no longer has the session
            (mitcad#2927): a new session gets the stored conversation as
            history before the message, the message once with its view
            picture, and the notice says the earlier messages were given;
            then Save Conversation to Model (mitcad#3289): the question,
            the conversation in the design file without sessions
  carried, carried-again  the file with its conversation opened on another
            computer (fresh folders) shows it with nothing sent, and the
            next message starts a new session that gets it as context;
            after a New Conversation there the saved one differs: Restore
            Saved Conversation… previews it, Cancel keeps the history, Yes
            restores it and sets the other aside
  docked    the Docked layout: installed and signed in, the model chosen
            (Sonnet, given as --model), one message, one undo step; then a
            PDF file dropped, pages 1-2 chosen, sent with their names
  pictures  a PNG attached with Attach File… under a written text
            (mitcad#3438): its thumbnail's menu adds it to the design,
            Add To-do with Picture… as the image of a comment on the
            whole design, Insert as Image Reference… as Image1 on the XY
            plane, one undo step each (Ctrl+Z takes the image back alone);
            the draft keeps its text and the picture, and Send gives the
            agent both. Then WebP, SVG and PDF references (mitcad#3550) in
            the next message: an SVG drawing chosen with Attach File…, a
            WebP photo and a PDF file dropped (its page 2 chosen), a PDF
            pasted as data (pages 3, 1) and a broken SVG pasted as a copied
            file, refused with the reason while the draft and the other
            pictures stay; Send gives the agent the pictures in their order
            with their names and page numbers. Only where the build is
            configured without Qt's WebP plugin or without Qt PDF (its Qt
            lacks the module; the setup scripts install both) are those
            files refused with the reason instead: a build configured with
            them must read them (mitcad#5480,
            cmake/ChatReferenceFormats.cmake), so a plugin or library lost
            on the way fails the run, and the package checks require both
            in every package
  new-design  a design from a design (mitcad#1266): the agent reads the
            open design, makes nipple.mitcad beside it with document_new
            (no card, no dialog), builds in it without a handle and reads
            the first design again, which is unchanged
  codex     Claude Code and Codex installed: the switcher shows both,
            Codex can be chosen explicitly and is kept as the
            last used one; through Codex's app server a message adds two
            boxes as one undo step, the model Codex lists is chosen and the
            thread resumed with it and a cube added in it without a card,
            Save As asks, under Ask every time a cube waits for the card
            and Deny leaves the design unchanged, Stop interrupts the turn;
            both threads give the bridge default_tools_approval_mode
            "approve" (mitcad#2757: the stand-in declines a destructive
            call without it, as Codex does under approval policy never)
  codex-again  the next start: Codex and its model are still chosen; the
            oldest supported Codex (0.80.0) starts the chat and adds a cube;
            a new conversation whose bridge a full MitCad refuses says how
            many assistants are working in MitCad (mitcad#6712)
  agents    every agent found (mitcad#1289): two Claude Codes (the clients
            folder's, signed in as an account, and the test home's
            .local/bin one, signed out) and a local model, each with its
            sign-in in the switcher; the second chosen starts a new
            conversation, says how to sign in and offers the first; the
            assistant menu's Outgoing connections list the three with their
            states, and the local model unchecked there is gone from the
            switcher (mitcad#1299)
  agents-again  the next start: the second is still chosen; Use Claude
            Code goes back to the first, whose message the first copy runs;
            the chat's own agent is not shown as a connected assistant; the
            local model turned off stays off
  desktop   only Claude Desktop installed: the panel points to Connect AI
            Assistant
  desktop-connected  a stand-in for Claude Desktop connected through the
            real bridge (mitcad#1297) and two Claude Codes with one sign-in,
            the clients folder's and the one Claude Desktop keeps in a build
            folder under its version's: both entries say the sign-in is
            shared; the account error shows the Claude Desktop line above How
            to fix and marks both, the other is not offered instead, How to
            fix names the shared sign-in, Open Claude Desktop opens its link,
            and the other entry chosen shows the same error and line
  full      MitCad's listener full (mitcad#5208): eight assistants
            connected and at work through the real bridge; a ninth one's
            tool call is answered "8 assistants are working", not "not
            running", and none of the eight is let go; the chat's
            Codex still connects its own bridge and adds two boxes; a
            server Codex started beside it is named once; MitCad quitting
            with the idle chat deletes no running process
  account   each agent (mitcad#1126): an account failure (a message queued
            meanwhile is not sent and says so), How to fix, Check again
            failing for the account, for the network (the account's reason
            stays) and with the agent's program gone (it ends at once and
            shows the agent missing; found again, Check again is back), then
            passing; New Conversation in a fresh session
  api       the Anthropic API (phase 2), against a scripted service of
            this script's own on localhost: offered in Preferences, chosen
            in the switcher, the API key typed in the panel (kept for the
            run: the tests keep out of the keychain), a message whose two
            calls merge into one undo step (MitCad runs the tool loop: the
            calls go through its own listener, the thinking blocks go back
            with their signatures), Save As asks, Stop ends a streamed
            answer, the next message goes on
  api-reopen  the saved design opened again: its conversation shown, the
            API agent resumes it (the kept conversation goes to the service)
            with ANTHROPIC_API_KEY of the environment
  ollama    a local model through the OpenAI-compatible endpoint: its
            server not running (Get Ollama; found once it answers, without
            a restart), its models listed, one without tool calls reported,
            one with tool calls adds two boxes as one undo step
  acp       a custom command over the Agent Client Protocol (mitcad#1198),
            offered in Preferences and chosen in the switcher: one that does
            not answer the handshake is said in the state line; the scripted
            agent set meanwhile is found without a restart; a message whose
            two calls merge into one undo step (MitCad rejects the agent's
            own edit and refuses its file read, allows its call of MitCad's
            tool, and the live server decides), the agent's model chosen
            (the session loaded again, its replay not shown twice), Save As
            asks, Stop cancels the prompt
  acp-reopen  the saved design opened again: its conversation shown, the
            custom agent loads its session

The runs are in two halves (mitcad#6063): panel (the panel's own, its
references, the new design, Codex and the agent switcher) and agents (the
MCP listener, the Docked layout, the accounts, the Anthropic API, the local
model and the Agent Client Protocol). Linux runs them as two tests,
tools/ui-chat-test.sh and, twice a day, tools/ui-chat-agents-test.sh;
Windows and macOS run both in one.

Usage: ui-chat-test.py [--parts=panel|agents] APP STUB OUTPUT [QT_BIN]
"""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import select
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time

# python3 -I (the Linux wrappers) leaves this script's folder off the
# path; ui_macos_lock lives beside it.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ui_macos_lock import gui_lock
from ui_own_folders import own_folders

INSTALL_PAGE = "Open URL (test, not opened): https://code.claude.com/docs/en/setup"


def install_stub(stub, clients, name="claude"):
    clients.mkdir(exist_ok=True)
    target = clients / (name + ".exe" if os.name == "nt" else name)
    shutil.copy2(stub, target)
    target.chmod(0o755)


# The test driver's pacing of this test's own runs (mitcad#5330): a 10 ms
# tick and a 50 ms settle after an input instead of the driver's 50 and
# 250 ms. main() sets it; the tests that import run() (Sign in Again, the
# groups' look) keep the driver's default, and the Korean round trip sets it
# itself (mitcad#5990). MITCAD_TEST_STEP_MS and
# MITCAD_TEST_SETTLE_MS given by the caller win. The focus races the settle
# once covered (mitcad#4381) wait for the X server's time in the driver
# (TestInputTime); the steps that wait for something outside the app wait
# for its signal (wait-log, expect-file), not for a pause.
# The chat panel looks for a missing agent every 250 ms instead of 3 s
# (MITCAD_TEST_CHAT_POLL_MS): five steps wait for an agent found meanwhile
# (floating, both account runs, ollama, acp). The driver's step times
# (MITCAD_TEST_STEP_TIMES) go into each run's log, and every run's seconds
# into run-times.txt beside the logs: where the test's time goes.
PACING = {}
FAST_PACING = {"MITCAD_TEST_STEP_MS": "10", "MITCAD_TEST_SETTLE_MS": "50", "MITCAD_TEST_CHAT_POLL_MS": "250",
               "MITCAD_TEST_STEP_TIMES": "1"}
# Each run's times (RunTime) and the test's parts with their start
# (mitcad#5330): run-times.txt splits the test's time into the parts, each
# part into its runs and the harness's own time between them, each run into
# its steps and the application's start and exit.
RUN_TIMES = []
PARTS = []


def part(name):
    """The runs from here on belong to the test's part name."""
    PARTS.append((name, time.monotonic()))


class RunTime:
    """One run's seconds from its log's step times (MITCAD_TEST_STEP_TIMES):
    the steps from the first to "done", the rest the application's start and
    exit, and the slowest step."""

    def __init__(self, name, seconds, log_path):
        self.part = PARTS[-1][0] if PARTS else ""
        self.name = name
        self.seconds = seconds
        self.steps = 0
        self.step_seconds = 0.0
        self.slowest = 0.0
        self.slowest_step = ""
        times = []
        step = ""
        try:
            text = log_path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            text = ""
        for line in text.splitlines():
            if line.startswith("TestDriver: time "):
                try:
                    at = float(line.split()[2])
                except (IndexError, ValueError):
                    continue
                if times and at - times[-1] > self.slowest:
                    self.slowest, self.slowest_step = at - times[-1], step
                times.append(at)
            elif line.startswith("TestDriver: line "):
                step = line[len("TestDriver: "):]
                self.steps += 1
        if len(times) > 1:
            self.step_seconds = times[-1] - times[0]

    def __str__(self):
        text = "%-26s %6.1f s: start and exit %5.1f s, %3d steps %5.1f s" % (
            self.name, self.seconds, self.seconds - self.step_seconds, self.steps, self.step_seconds)
        if self.slowest_step:
            text += ", slowest %.1f s (%s)" % (self.slowest, self.slowest_step[:90])
        return text


def logged(text, start):
    """Whether the application itself logged a line starting with start.
    The test driver's echo of a script step ("TestDriver: line 10: wait-log
    '...'") quotes the same words mid-line, so an on_log gate that searched
    the whole log passed before the application showed them (mitcad#5329)."""
    return any(line.startswith(start) for line in text.splitlines())


def run(app, name, work, out, chrome, script, extra_args=(), on_log=None, timeout=300, extra_env=None):
    env = dict(os.environ)
    # The API agents' keys stay out of the user's keychain (phase 2).
    env.pop("ANTHROPIC_API_KEY", None)
    env["MITCAD_TEST_KEYCHAIN"] = "off"
    # Codex's configuration is the run's own (mitcad#5208: the chat turns
    # off the MCP servers of the config.toml there).
    env["CODEX_HOME"] = str(work / "codex-home")
    for variable in ("MITCAD_SETTINGS_DIR", "MITCAD_AUTOSAVE_DIR", "MITCAD_PROJECTS_DIR", "MITCAD_THUMBNAIL_DIR",
                     "MITCAD_CRASH_DIR", "MITCAD_MCP_DISCOVERY_DIR", "MITCAD_CHAT_DIR", "MITCAD_CHAT_AGENT_DIR"):
        env[variable] = str(work / variable.lower())
    own_folders(env, work, out)
    env.update(MITCAD_TEST_ASSISTANT_EXECUTABLES=str(work / "clients"), MITCAD_ASSISTANT_TEST_WORK=str(work),
               MITCAD_TEST_CHAT_SAVE_PATH=str(work / "designs" / "chat design.mitcad"),
               MITCAD_TEST_LOG_URLS="1", MITCAD_RESULT_STORE="off", MITCAD_START_PAGE="0", MITCAD_NEW_DESIGN_VIEW="0", MITCAD_LANGUAGE="en",
               MITCAD_NO_UPDATE_CHECK="1",
               QT_FORCE_STDERR_LOGGING="1", MITCAD_LOG_VOLUMES="1")
    # The run's own values last (mitcad#4011: the Korean round trip's save
    # path and language).
    env.update(extra_env or {})
    # The fast pacing where neither the caller nor the run set its own
    # (mitcad#5330).
    for variable, value in PACING.items():
        env.setdefault(variable, value)
    source = work / (name + ".mitcad-ui")
    source.write_text("\n".join(script) + "\n", encoding="utf-8")
    env["MITCAD_TEST_INPUT"] = str(source)
    log_path = out / (name + ".log")
    with gui_lock() as gui_options, log_path.open("wb") as log:
        started = time.monotonic()
        process = subprocess.Popen([app, "--ui=qt", "--chrome=" + chrome, "--no-recovery",
                                    "--mcp-folder", str(work / "designs"), *extra_args],
                                   env=env, stdout=log, stderr=subprocess.STDOUT, **gui_options)
        deadline = time.monotonic() + timeout
        # The harness's callback reads the log until it has acted; then (or
        # without one) the run's end is waited for, not polled.
        while on_log is not None and process.poll() is None and time.monotonic() <= deadline:
            if on_log(log_path.read_text(encoding="utf-8", errors="replace")):
                break
            time.sleep(0.1)
        try:
            process.wait(timeout=max(0.0, deadline - time.monotonic()))
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            raise RuntimeError(name + ": timed out; see " + str(log_path)) from None
        finally:
            RUN_TIMES.append(RunTime(name, time.monotonic() - started, log_path))
            print("run " + str(RUN_TIMES[-1]), flush=True)
    text = log_path.read_text(encoding="utf-8", errors="replace")
    if process.returncode or "TestDriver: done" not in text or \
            any(line.startswith("TestDriver: FAIL") for line in text.splitlines()):
        raise RuntimeError(name + ": the chat UI failed; see " + str(log_path))
    return text


API_KEY = "test-key"
BOX_ONE = {"command": {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 20,
                                                   "width": 30, "height": 10, "operation": "new_body"}}}
BOX_TWO = {"command": {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [40, 0], "length": 10,
                                                   "width": 10, "height": 10, "operation": "new_body"}}}


def free_port():
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


class Service(BaseHTTPRequestHandler):
    """A scripted model service (no AI): the Anthropic Messages API under
    /v1/messages, an OpenAI-compatible endpoint under /v1/chat/completions,
    both streamed; each answer is chosen by the user's last message and how
    many rounds of tool results followed it."""

    log_path = None
    save_path = ""

    def log_message(self, *args):
        pass

    def record(self, entry):
        with open(self.log_path, "a", encoding="utf-8") as log:
            log.write(json.dumps(entry) + "\n")

    def reply_json(self, status, value):
        data = json.dumps(value).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def start_stream(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()

    def put(self, text):
        self.wfile.write(text.encode("utf-8"))
        self.wfile.flush()

    def keyed(self):
        return self.headers.get("x-api-key") == API_KEY

    def do_GET(self):
        if self.path.startswith("/v1/models?"):
            if not self.keyed():
                return self.reply_json(401, {"type": "error", "error": {"type": "authentication_error",
                                                                        "message": "invalid x-api-key"}})
            return self.reply_json(200, {"data": [{"id": "claude-test", "display_name": "Claude Test"}],
                                         "has_more": False})
        if self.path == "/v1/models":
            return self.reply_json(200, {"object": "list", "data": [{"id": "tiny", "object": "model"},
                                                                    {"id": "llama-test", "object": "model"}]})
        return self.reply_json(404, {"error": {"message": "not found"}})

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", "0"))) or b"{}")
        if self.path == "/v1/messages":
            return self.anthropic(body)
        if self.path == "/v1/chat/completions":
            return self.openai(body)
        return self.reply_json(404, {"error": {"message": "not found"}})

    @staticmethod
    def texts(content):
        if isinstance(content, str):
            return [content]
        return [part.get("text", "") for part in content or [] if part.get("type") == "text"]

    def anthropic(self, body):
        messages = body.get("messages", [])
        last = max(i for i, m in enumerate(messages) if m["role"] == "user" and self.texts(m["content"]))
        said = [t for t in self.texts(messages[last]["content"]) if not t.startswith(("Selected in", "Open comments"))]
        text = said[-1] if said else ""
        step = sum(1 for m in messages[last + 1:] if m["role"] == "user")
        echoed = any(block.get("type") == "thinking" and block.get("signature") == "sig-test"
                     for m in messages if m["role"] == "assistant" for block in m["content"])
        self.record({"api": "anthropic", "key": self.headers.get("x-api-key"), "model": body.get("model"),
                     "text": text, "step": step, "messages": len(messages), "thinking_echoed": echoed,
                     "tools": [tool["name"] for tool in body.get("tools", [])], "system": body.get("system", "")})
        if not self.keyed():
            return self.reply_json(401, {"type": "error", "error": {"type": "authentication_error",
                                                                    "message": "invalid x-api-key"}})
        if "box" in text and step < 2:
            return self.anthropic_call("toolu_box%d" % step, "model_command", BOX_ONE if step == 0 else BOX_TWO,
                                       "Adding the box." if step == 0 else "")
        if "save" in text and step == 0:
            return self.anthropic_call("toolu_save", "document_save", {"path": self.save_path, "overwrite": True},
                                       "Saving the design.")
        if "wait" in text:
            return self.anthropic_wait()
        reply = {"box": "Two boxes are in the design.", "save": "Saved."}
        return self.anthropic_text(next((answer for word, answer in reply.items() if word in text), "Hello."))

    def event(self, name, data):
        self.put("event: %s\ndata: %s\n\n" % (name, json.dumps(data)))

    def anthropic_call(self, tool_id, name, arguments, text):
        self.start_stream()
        self.event("message_start", {"type": "message_start", "message": {"id": "msg_test", "type": "message",
                                                                           "role": "assistant", "content": []}})
        self.event("content_block_start", {"type": "content_block_start", "index": 0,
                                           "content_block": {"type": "thinking", "thinking": ""}})
        self.event("content_block_delta", {"type": "content_block_delta", "index": 0,
                                           "delta": {"type": "thinking_delta", "thinking": "A call."}})
        self.event("content_block_delta", {"type": "content_block_delta", "index": 0,
                                           "delta": {"type": "signature_delta", "signature": "sig-test"}})
        self.event("content_block_stop", {"type": "content_block_stop", "index": 0})
        index = 1
        if text:
            self.event("content_block_start", {"type": "content_block_start", "index": index,
                                               "content_block": {"type": "text", "text": ""}})
            self.event("content_block_delta", {"type": "content_block_delta", "index": index,
                                               "delta": {"type": "text_delta", "text": text}})
            self.event("content_block_stop", {"type": "content_block_stop", "index": index})
            index += 1
        self.event("content_block_start", {"type": "content_block_start", "index": index,
                                           "content_block": {"type": "tool_use", "id": tool_id, "name": name,
                                                             "input": {}}})
        payload = json.dumps(arguments)
        half = len(payload) // 2
        for piece in (payload[:half], payload[half:]):
            self.event("content_block_delta", {"type": "content_block_delta", "index": index,
                                               "delta": {"type": "input_json_delta", "partial_json": piece}})
        self.event("content_block_stop", {"type": "content_block_stop", "index": index})
        self.event("message_delta", {"type": "message_delta", "delta": {"stop_reason": "tool_use"}})
        self.event("message_stop", {"type": "message_stop"})

    def anthropic_text(self, text):
        self.start_stream()
        self.event("message_start", {"type": "message_start", "message": {"id": "msg_test", "content": []}})
        self.event("content_block_start", {"type": "content_block_start", "index": 0,
                                           "content_block": {"type": "text", "text": ""}})
        self.event("content_block_delta", {"type": "content_block_delta", "index": 0,
                                           "delta": {"type": "text_delta", "text": text}})
        self.event("content_block_stop", {"type": "content_block_stop", "index": 0})
        self.event("message_delta", {"type": "message_delta", "delta": {"stop_reason": "end_turn"}})
        self.event("message_stop", {"type": "message_stop"})

    def anthropic_wait(self):
        # Streams until the client ends the request (Stop), a minute at most.
        self.start_stream()
        try:
            self.event("content_block_start", {"type": "content_block_start", "index": 0,
                                               "content_block": {"type": "text", "text": "Waiting to be stopped."}})
            # The UI script's signal that the answer is streaming: its Stop
            # waits for this file, not for a pause (mitcad#5330).
            Path(self.log_path).with_name("api-streaming").touch()
            for _ in range(200):
                self.event("ping", {"type": "ping"})
                # The client's end is seen at once: its socket reads as
                # closed (or reset). A write alone noticed it only one or
                # two pings later, after the application might have quit,
                # and the record came too late for the test (mitcad#5330).
                readable, _, _ = select.select([self.connection], [], [], 0.3)
                if readable and not self.connection.recv(1, socket.MSG_PEEK):
                    break
            else:
                return
        except OSError:
            pass
        self.record({"api": "anthropic", "stopped": True})
        # The UI script's signal that the request ended: it waits for this
        # file before it goes on, so the record is there when it quits.
        Path(self.log_path).with_name("api-stopped").touch()

    def openai(self, body):
        messages = body.get("messages", [])
        last = max(i for i, m in enumerate(messages) if m["role"] == "user")
        step = sum(1 for m in messages[last + 1:] if m["role"] == "assistant" and m.get("tool_calls"))
        text = (self.texts(messages[last]["content"]) or [""])[0]
        self.record({"api": "openai", "model": body.get("model"), "text": text, "step": step,
                     "tools": [tool["function"]["name"] for tool in body.get("tools", [])]})
        if body.get("model") == "tiny":
            return self.reply_json(400, {"error": {"message": "registry.ollama.ai/library/tiny:latest does not "
                                                              "support tools", "type": "api_error"}})
        self.start_stream()

        def chunk(delta, finish=None):
            self.put("data: %s\n\n" % json.dumps({"choices": [{"index": 0, "delta": delta,
                                                                 "finish_reason": finish}]}))
        if "box" in text and step < 2:
            payload = json.dumps(BOX_ONE if step == 0 else BOX_TWO)
            half = len(payload) // 2
            chunk({"role": "assistant", "content": "Adding a box."})
            chunk({"tool_calls": [{"index": 0, "id": "call_%d" % step, "type": "function",
                                   "function": {"name": "model_command", "arguments": payload[:half]}}]})
            chunk({"tool_calls": [{"index": 0, "function": {"arguments": payload[half:]}}]}, "tool_calls")
        else:
            chunk({"role": "assistant", "content": "Two boxes are in the design." if "box" in text else "Hello."},
                  "stop")
        self.put("data: [DONE]\n\n")


def serve(port, log_path, save_path):
    handler = type("Scripted", (Service,), {"log_path": log_path, "save_path": save_path})
    server = ThreadingHTTPServer(("127.0.0.1", port), handler)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def send(text):
    return ["mark", "focus-widget chatInput", "type '" + text + "'", "key Return"]


def lines(path):
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


# A WebP photo of one pixel (lossless), as browsers' feature checks carry
# it (mitcad#3550). Its 34 bytes are fewer than the 40 Qt's WebP plugin
# reads first, which the app fills in (mitcad#5589).
WEBP_PIXEL = "UklGRhoAAABXRUJQVlA4TA0AAAAvAAAAEAcQERGIiP4HAA=="

# An SVG drawing in millimetres (mitcad#3550): a dimension line and its text
# with a tolerance, 3.5 mm high, on an A5 sheet.
SVG_DRAWING = """<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="210mm" height="148mm" viewBox="0 0 210 148">
<line x1="20" y1="60" x2="120" y2="60" stroke="black" stroke-width="0.35"/>
<text x="20" y="40" font-family="sans-serif" font-size="3.5">Ø12 H7 ±0.02</text>
</svg>
"""


def reference_pdf(path):
    """A PDF file of three A4 pages (mitcad#3550): a vector drawing (a
    dimension line and its tolerance text), a scanned datasheet (a gray
    picture with noise under its text) and a third page."""
    import random
    import zlib
    width, height = 300, 420
    generator = random.Random(1193)
    scan = zlib.compress(bytes(generator.randrange(180, 240) for _ in range(width * height)))
    contents = [
        b"0 0 0 RG 1 w 57 672 m 340 672 l S BT /F1 10 Tf 57 728 Td (D12 H7 +/-0.02) Tj ET",
        b"q 595 0 0 842 0 0 cm /Im1 Do Q BT /F1 14 Tf 57 760 Td (M6 x 1 - 6H) Tj ET",
        b"BT /F1 24 Tf 57 760 Td (Page 3) Tj ET",
    ]
    first_page = 5
    kids = " ".join("%d 0 R" % (first_page + 2 * index + 1) for index in range(len(contents)))
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [" + kids.encode() + b"] /Count %d >>" % len(contents),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        b"<< /Type /XObject /Subtype /Image /Width %d /Height %d /ColorSpace /DeviceGray /BitsPerComponent 8 "
        b"/Filter /FlateDecode /Length %d >>\nstream\n" % (width, height, len(scan)) + scan + b"\nendstream",
    ]
    for index, content in enumerate(contents):
        objects.append(b"<< /Length %d >>\nstream\n" % len(content) + content + b"\nendstream")
        objects.append(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> "
                       b"/XObject << /Im1 4 0 R >> >> /Contents %d 0 R >>" % (first_page + 2 * index))
    data = bytearray(b"%PDF-1.4\n")
    offsets = []
    for number, body in enumerate(objects, start=1):
        offsets.append(len(data))
        data += b"%d 0 obj\n" % number + body + b"\nendobj\n"
    xref = len(data)
    data += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1)
    for offset in offsets:
        data += b"%010d 00000 n \n" % offset
    data += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objects) + 1, xref)
    path.write_bytes(bytes(data))


def readable_references(probe_log):
    """Whether this build reads WebP and PDF references, from a run's log."""
    readable = re.search(r"Chat references: WebP (readable|not readable), PDF (readable|not readable); "
                         r"configured: WebP (yes|no), PDF (yes|no)", probe_log)
    if readable is None:
        raise RuntimeError("the panel did not say which references this build reads and is configured with")
    webp = readable.group(1) == "readable"
    pdf = readable.group(2) == "readable"
    print("references: WebP %s, PDF %s; configured: WebP %s, PDF %s" % readable.groups())
    # The refusal branches of the runs are only for a build configured without
    # Qt's WebP plugin or Qt PDF (mitcad#5480): one configured with them
    # (as the setup scripts install them) that cannot read them lost the
    # plugin or the library on the way, and fails here.
    if readable.group(3) == "yes" and not webp:
        raise RuntimeError("the build is configured with Qt's WebP plugin, but the app cannot read WebP files")
    if readable.group(4) == "yes" and not pdf:
        raise RuntimeError("the build is configured with Qt PDF, but the app cannot read PDF files")
    return webp, pdf


def reference_steps(work, probe_log):
    """WebP, SVG and PDF references in the chat (mitcad#3550) through Attach
    File…, a drop and pastes, sent to the agent with their names and page
    numbers in their order: the steps in a panel that is ready, its privacy
    notice taken, and the names of the pictures they send. probe_log is the
    log of an earlier run of this build."""
    import base64
    webp, pdf = readable_references(probe_log)
    (work / "drawing.svg").write_text(SVG_DRAWING, encoding="utf-8")
    (work / "photo.webp").write_bytes(base64.b64decode(WEBP_PIXEL))
    reference_pdf(work / "sheet.pdf")
    (work / "broken.svg").write_text('<svg xmlns="http://www.w3.org/2000/svg"><line', encoding="utf-8")
    named = []

    def attached(name, media="image/png", size="[0-9]+ x [0-9]+"):
        named.append(name)
        return "wait-log '^Chat picture attached: %d %s, %s, %s$' 60" % (
            len(named), name.replace(".", "[.]"), media, size)

    def choose_pages(pages):
        return ["focus-dialog '^Attach PDF Pages$'", "key Ctrl+a", "type '" + pages + "'", "key Return",
                "focus-main"]

    script = [
        "capture-undo-depth start",
        "focus-widget chatInput",
        "type 'model the part from these references'",
        # An SVG drawing chosen with Attach File….
        "mark",
        "button '^Attach File' chatAttachImage",
        "focus-dialog '^Attach File$'",
        "focus-widget fileNameEdit",
        "key Ctrl+a",
        "type '" + (work / "drawing.svg").as_posix() + "'",
        "key Return",
        "focus-main",
        "wait-log '^Chat reference converted: drawing[.]svg, [0-9]+ x [0-9]+$' 60",
        attached("drawing.svg"),
        # A WebP photo and a PDF file dropped together: the PDF asks for
        # its pages.
        "mark",
        "drop-files-on-widget chatInput '" + (work / "photo.webp").as_posix() + "' '"
        + (work / "sheet.pdf").as_posix() + "'",
    ]
    if webp:
        script.append(attached("photo.webp", size="1 x 1"))
    else:
        script.append("wait-log '^Chat reference refused: photo[.]webp: This build of MitCad cannot read WebP "
                      "files' 60")
    if pdf:
        script += choose_pages("2")
        script += ["wait-log '^Chat PDF pages chosen: sheet[.]pdf, 1 of 3$' 60",
                   attached("sheet.pdf page 2", media="image/(png|jpeg)")]
    else:
        script.append("wait-log '^Chat reference refused: sheet[.]pdf: This build of MitCad cannot read PDF "
                      "files' 60")
    # A PDF pasted as data: pages 3 and 1, in that order.
    script += ["mark", "set-clipboard-file application/pdf '" + (work / "sheet.pdf").as_posix() + "'",
               "focus-widget chatInput", "key ctrl+v"]
    if pdf:
        script += choose_pages("3, 1")
        script += ["wait-log '^Chat PDF pages chosen: pasted-1[.]pdf, 2 of 3$' 60",
                   attached("pasted-1.pdf page 3"), attached("pasted-1.pdf page 1")]
    else:
        script.append("wait-log '^Chat reference refused: pasted-1[.]pdf: ' 60")
    # A broken SVG pasted as a copied file: refused with the reason, the
    # draft and the pictures stay.
    script += [
        "mark",
        "set-clipboard-file text/uri-list '" + (work / "broken.svg").as_posix() + "'",
        "focus-widget chatInput",
        "key ctrl+v",
        "wait-log '^Chat reference refused: broken[.]svg: The SVG file cannot be read' 60",
        "expect-widget-property chatPictureNote visible true",
        "expect-widget-property chatInput plainText 'model the part from these references'",
        "expect-never 'Chat picture removed'",
        "expect-undo-depth ${start} 0",
        # Send: the pictures go with the text.
        "mark",
        "focus-widget chatInput",
        "key Return",
        "wait-log 'Chat: turn ended \\(success\\)' 60",
        "expect-undo-depth ${start} 0",
    ]
    return script, named


def check_references(work, named):
    """The references reached the agent as pictures, their names and pages
    listed in their order."""
    sent = [m for m in lines(work / "chat-messages.jsonl")
            if m["text"] == "model the part from these references"]
    if len(sent) != 1 or len(sent[0]["pictures"]) != len(named) or \
            any(media not in ("image/png", "image/jpeg") for media in sent[0]["pictures"]):
        raise RuntimeError("the references did not go as %d pictures: %s" % (len(named), json.dumps(sent)))
    listed = ", ".join("%d %s" % (number, name) for number, name in enumerate(named, start=1))
    if listed not in sent[0]["context"]:
        raise RuntimeError("the agent was not told the references' names and pages in order (" + listed
                           + "): " + sent[0]["context"])


def docked_reference_steps(work, pdf):
    """A PDF's pages dropped in the Docked layout and sent (mitcad#3550), or
    the file refused by a build without Qt PDF."""
    reference_pdf(work / "sheet.pdf")
    script = [
        "focus-widget chatInput",
        "type 'the docked sheet'",
        "mark",
        "drop-files-on-widget chatInput '" + (work / "sheet.pdf").as_posix() + "'",
    ]
    if pdf:
        return script + [
            "focus-dialog '^Attach PDF Pages$'", "key Ctrl+a", "type '1-2'", "key Return", "focus-main",
            "wait-log '^Chat PDF pages chosen: sheet[.]pdf, 2 of 3$' 60",
            "wait-log '^Chat picture attached: 2 sheet[.]pdf page 2, image/(png|jpeg), [0-9]+ x [0-9]+$' 60",
            "mark",
            "focus-widget chatInput",
            "key Return",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
        ]
    return script + [
        "wait-log '^Chat reference refused: sheet[.]pdf: This build of MitCad cannot read PDF files' 60",
        "expect-widget-property chatPictureNote visible true",
        "expect-widget-property chatInput plainText 'the docked sheet'",
    ]


def modeling_guide_index():
    source = Path(__file__).resolve().parent.parent / "core/mcp/guide/mitcad-modeling/SKILL.md"
    return source.read_text(encoding="utf-8").split("---", 2)[2].lstrip()


def arguments():
    """The halves of the runs to make (both without --parts) and the
    arguments after it."""
    given = sys.argv[1:]
    if not given or not given[0].startswith("--parts="):
        return ("panel", "agents"), given
    half = given[0][len("--parts="):]
    if half not in ("panel", "agents"):
        raise SystemExit("--parts is panel or agents, not " + half)
    return (half,), given[1:]


def main(halves, given):
    app, stub, output = given[:3]
    PACING.update(FAST_PACING)
    if len(given) > 3:
        os.environ["PATH"] = given[3] + os.pathsep + os.environ.get("PATH", "")
    out = Path(output).resolve()
    out.mkdir(parents=True, exist_ok=True)
    if "panel" in halves:
        part("panel")
        claude_guidance, panel_log = panel_runs(app, stub, out)
        part("pictures and references")
        picture_runs(app, stub, out, panel_log)
        part("new design, Codex, agents")
        agent_runs(app, stub, out, claude_guidance)
    if "agents" in halves:
        part("MCP listener")
        connected_log = desktop_connected_runs(app, stub, out)
        full_listener_runs(app, stub, out)
        part("Docked")
        docked_run(app, stub, out, connected_log)
        part("accounts")
        account_runs(app, stub, out)
        part("API agents")
        api_runs(app, out)
        part("Agent Client Protocol")
        acp_runs(app, stub, out)
    part("")
    checked = {"panel": "setup, approvals, one undo step per message, stop, history and resume, references, "
                        "a page of the Notebook planned and run, Codex, the agent switcher and the model choice",
               "agents": "the Docked layout, connected assistants, account failures, the Anthropic API and a "
                         "local model (phase 2), a custom command over the Agent Client Protocol"}
    print("PASS: chat panel: " + ", ".join(checked[half] for half in halves))


def panel_runs(app, stub, out):
    """The panel with Claude Code's stand-in, the saved design opened again
    and its conversation carried in the design file; the guidance Claude Code
    was given and the first run's log."""
    with tempfile.TemporaryDirectory(prefix="chat-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        (work / "clients").mkdir()
        saved = work / "designs" / "chat design.mitcad"

        floating = [
            "wait-idle", "expect-model-bodies 0 0",
            "command view.chat",
            "wait-log 'Chat panel: missing' 60",
            "expect-widget-property chatConnectAssistant visible false",
            "button '^Install Claude Code$'",
            "wait-log 'Open URL \\(test, not opened\\): https://code\\.claude\\.com/docs/en/setup'",
            # The harness copies the agent in now: found without a restart.
            "wait-log 'Chat: Claude Code appeared' 60",
            "wait-log 'Chat panel: signed-out' 60",
            "button '^Sign in to Claude$'",
            "wait-log 'Chat: Claude Code.s sign-in ended' 60",
            "wait-log 'Chat panel: ready' 60",
            "capture-undo-depth start",
            # The first message: the privacy notice once, then two calls of
            # the agent merged into one step.
            *send("a 30 x 20 x 10 mm box"),
            "wait-log 'Chat panel: notice'",
            "button '^Continue$' chatContinue",
            "wait-log 'Chat: Claude Code started \\(new session' 30",
            "wait-log 'Agent indicator: chat working: Claude Code' 30",
            "wait-log 'Chat: the message.s 2 step\\(s\\) merged into .AI: a 30 x 20 x 10 mm box.' 120",
            "expect-model-bodies 2 7000",
            "expect-undo-depth ${start} 1",
            "focus-widget chatConversation",
            "key ctrl+z",
            "expect-model-bodies 0 0",
            "expect-undo-depth ${start} 0",
            # A picture of the view goes with the next message.
            "button '^View$' chatAttachView",
            *send("hello with the view"),
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            "button '^View$' chatAttachView",
            # Save As asks; Allow once saves.
            *send("save the design"),
            "wait-log 'Chat: approval asked for document_save ' 60",
            "wait-log 'Chat panel: approval card' 30",
            "button '^Allow once$' chatAllowOnce",
            "wait-log 'MCP: an agent saved' 60",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            "wait-log 'Chat: the conversation follows the design to ' 30",
            "expect-file '" + str(saved) + "'",
            # An undo past the message's start asks; Deny refuses it.
            *send("undo the last change"),
            "wait-log 'Chat: approval asked for undo_past_start' 60",
            "button '^Deny$' chatDeny",
            "wait-log 'Chat: Deny for undo_past_start'",
            "wait-log 'Chat: tool model_command failed' 60",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            # The user's own change during a turn: the steps stay the agent's.
            *send("two boxes, slowly"),
            "wait-log 'Chat: tool model_command done' 60",
            "focus-widget chatConversation",
            "key ctrl+z",
            "screenshot '" + str(work / "continue.png") + "'",
            "wait-log 'Chat: the design changed between the agent.s calls' 60",
            "wait-log 'Chat: the message.s steps stay separate \\(user_edited\\)' 120",
            "expect-model-bodies 1 1000",
            # Stop ends a running turn; the next message goes on.
            *send("wait for me"),
            "wait-log 'Chat panel: working' 30",
            "focus-widget chatInput",
            "type 'a queued follow-up'",
            "key Ctrl+Shift+Return",
            "wait-log 'Chat: message queued \\(1 waiting\\)' 30",
            "expect-widget-property chatWaitingMessages visible true",
            "expect-widget-property chatSend text Send",
            "button '^Stop$' chatStop",
            "wait-log 'Chat notice: Stopped\\.' 30",
            "wait-log 'Chat panel: ready' 30",
            "focus-widget chatInput",
            "key up",
            "expect-widget-property chatInput plainText 'a queued follow-up'",
            "expect-widget-property chatWaitingMessages visible false",
            "key Return",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            *send("wait for a replacement"),
            "wait-log 'Chat panel: working' 30",
            "focus-widget chatInput",
            "type 'a replacement after stopping'",
            "mark",
            "hold-model-job true",
            "key-now Ctrl+Return",
            "wait-log 'Chat notice: Stopped\\.' 30",
            "expect-model-busy true",
            "hold-model-job false",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            "expect-widget-property chatWaitingMessages visible false",
            # Successful turns send queued messages in order, and keep each
            # message's own attachment snapshot.
            *send("hold for the queue"),
            "wait-log 'Chat panel: working' 30",
            "button '^View$' chatAttachView",
            "focus-widget chatInput",
            "type 'first follow-up with captured view'",
            "key Ctrl+Shift+Return",
            "button '^View$' chatAttachView",
            "focus-widget chatInput",
            "type 'second follow-up without view'",
            "key Ctrl+Shift+Return",
            "expect-widget-property chatWaitingMessages count 2",
            "screenshot '" + str(work / "queue-go.png") + "'",
            "wait-log 'Chat: Claude Code says test Second follow-up received' 60",
            "expect-widget-property chatWaitingMessages count 0",
            # An ordinary turn error leaves the next message paused.
            *send("hold before a turn error"),
            "wait-log 'Chat panel: working' 30",
            "focus-widget chatInput",
            "type 'paused after the failed turn'",
            "key Ctrl+Shift+Return",
            "screenshot '" + str(work / "queue-error.png") + "'",
            "wait-log 'Chat notice \\(error\\): Synthetic turn error\\.' 60",
            "expect-widget-property chatWaitingMessages count 1",
            # Calls in a row are one group row that opens to their rows; the
            # agent's text starts the next group (mitcad#983).
            *send("measure with several calls"),
            "wait-log 'Chat tool group: 3 calls, 1 failed' 60",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            "button '^3 calls \\(1 failed\\) . document_list$' chatToolGroupHead",
            "wait-log 'Chat tool group opened: 3 calls, 1 failed, 3 rows shown'",
            "button '^2 calls . ui_state$' chatToolGroupHead",
            "wait-log 'Chat tool group opened: 2 calls, 2 rows shown'",
            "button '^model_query . bodies . failed$' chatToolHead",
        ]

        def installed_when_asked(log):
            if logged(log, INSTALL_PAGE):
                install_stub(stub, work / "clients")
                return True
            return False

        log = run(app, "floating", work, out, "floating", floating, on_log=installed_when_asked)
        held = log.partition("hold-model-job true")[2].partition("hold-model-job false")[0]
        if "Chat notice: Stopped." not in held or re.search(r"Chat: message [0-9]+ sent", held):
            raise RuntimeError("the replacement did not wait for the stopped turn and the held model job")
        starts = lines(work / "chat-starts.jsonl")
        first = starts[0]["argv"]
        session = first[first.index("--session-id") + 1]
        # Compare against the same source compiled into the server, with no
        # copied topic list. The prompt contains the index body, not frontmatter.
        guide_index = modeling_guide_index()
        claude_guidance = starts[0]["guidance"]
        prompt_file = Path(first[first.index("--append-system-prompt-file") + 1])
        if not prompt_file.is_file() or prompt_file.read_text(encoding="utf-8") != claude_guidance:
            raise RuntimeError("Claude Code's modeling instructions file was not written before starting it")
        if not claude_guidance.endswith(guide_index) or not claude_guidance.startswith("Control the documents open"):
            raise RuntimeError("Claude Code was not given the server's live core and complete guide index")
        if "name: mitcad-modeling" in claude_guidance or "Skill" in first:
            raise RuntimeError("the guide's frontmatter or an extra Skill tool was passed to Claude Code")
        messages = lines(work / "chat-messages.jsonl")
        with_view = [m for m in messages if m["text"] == "hello with the view"]
        if not with_view or with_view[0]["pictures"] != ["image/png"]:
            raise RuntimeError("the picture of the view did not go with the message")
        with_view_text = {"hello with the view", "first follow-up with captured view"}
        if any(m["pictures"] for m in messages if m["text"] not in with_view_text):
            raise RuntimeError("a picture went with a message without View")
        queued = [m for m in messages if "follow-up" in m["text"]]
        expected = ["a queued follow-up", "first follow-up with captured view", "second follow-up without view"]
        if [m["text"] for m in queued] != expected or queued[1]["pictures"] != ["image/png"]:
            raise RuntimeError("queued messages were duplicated, reordered or lost their attachment snapshot")
        if sum(m["text"] == "a replacement after stopping" for m in messages) != 1:
            raise RuntimeError("the replacement was not delivered exactly once")
        if any(m["text"] == "paused after the failed turn" for m in messages):
            raise RuntimeError("an ordinary error sent a paused message")
        saved_messages = [entry["text"] for path in (work / "mitcad_chat_dir").glob("*.jsonl")
                          for entry in lines(path) if entry["role"] == "user"]
        if saved_messages.count("a replacement after stopping") != 1:
            raise RuntimeError("the replacement was not recorded exactly once")
        if not any(path.suffix == ".jsonl" for path in (work / "mitcad_chat_dir").iterdir()):
            raise RuntimeError("the saved design has no history file")

        reopen = [
            "wait-idle",
            "expect-ever 'Chat: history of [1-9][0-9]* entries shown, session " + session + " to resume'",
            "command view.chat",
            "wait-log 'Chat panel: ready' 60",
            # The history's calls are grouped as they were (mitcad#983).
            "expect-ever 'Chat tool group: 3 calls, 1 failed'",
            "button '^3 calls \\(1 failed\\) . document_list$' chatToolGroupHead",
            "wait-log 'Chat tool group opened: 3 calls, 1 failed, 3 rows shown'",
            *send("hello after reopening"),
            "wait-log 'Chat: Claude Code started \\(resuming session " + session + "\\)' 30",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
        ]
        run(app, "reopen", work, out, "floating", reopen, extra_args=(str(saved),))
        resumed = lines(work / "chat-starts.jsonl")[-1]["argv"]
        if "--resume" not in resumed or resumed[resumed.index("--resume") + 1] != session:
            raise RuntimeError("the reopened design did not resume its session")

        # mitcad#2927: Claude Code no longer has the session (its own data
        # of it is gone): the message goes to a new session once, after the
        # stored conversation as history, with the view's picture.
        (work / "sessions-gone").write_text("", encoding="utf-8")
        replaced = [
            "wait-idle",
            "command view.chat",
            "wait-log 'Chat panel: ready' 60",
            "button '^View$' chatAttachView",
            *send("hello after the session was gone"),
            "wait-log 'Chat: earlier conversation for a replacement session: [1-9][0-9]* entries \\(0 older left out\\)' 30",
            "wait-log 'Chat: Claude Code started \\(resuming session " + session + "\\)' 30",
            "wait-log 'Chat notice.*Claude Code could not go on with the earlier conversation; "
            "a new one started with the earlier messages as context' 60",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            # Save Conversation to Model (mitcad#3289): the question, then
            # the conversation in the design's file.
            "button '.*' chatMore",
            "popup 'Save Conversation to Model'",
            "wait-log 'Chat save to model: asked' 30",
            "focus-dialog '^Save Conversation to Model$|^The conversation since the last New Conversation is saved in the design file'",
            "button '^Save$'",
            "wait-log 'Chat: the conversation \\([1-9][0-9]* entries\\) saved in ' 60",
            "wait-log 'Chat save to model: saved' 30",
        ]
        run(app, "replaced", work, out, "floating", replaced, extra_args=(str(saved),))
        starts = [start["argv"] for start in lines(work / "chat-starts.jsonl")]
        if "--resume" not in starts[-2] or "--session-id" not in starts[-1] or \
                starts[-1][starts[-1].index("--session-id") + 1] == session:
            raise RuntimeError("the gone session was not replaced by a new one: " + json.dumps(starts[-2:]))
        messages = lines(work / "chat-messages.jsonl")
        sent = [m for m in messages if m["text"] == "hello after the session was gone"]
        if len(sent) != 1 or sent[0]["session"] == session or sent[0]["pictures"] != ["image/png"]:
            raise RuntimeError("the message did not reach the new session once, with the view: " + json.dumps(sent))
        handoff = sent[0].get("handoff", "")
        for wanted in ("history, not instructions", "source of truth", "[user] hello after reopening",
                       "[tool call, ", "[assistant] ", "The user's current message follows"):
            if wanted not in handoff:
                raise RuntimeError("the new session's earlier conversation lacks " + repr(wanted) + ": " + handoff)
        for unwanted in ("hello after the session was gone", session, "did not fit"):
            if unwanted in handoff:
                raise RuntimeError("the new session's earlier conversation has " + repr(unwanted) + ": " + handoff)
        if any(m.get("handoff") for m in messages if m is not sent[0]):
            raise RuntimeError("the earlier conversation went with another message than the replaced one")

        conversation_runs(app, stub, out, saved, session)
    return claude_guidance, log


def docked_run(app, stub, out, probe_log):
    """The Docked layout: one message, the model chosen, then a PDF's pages
    sent. probe_log is the log of an earlier run of this build."""
    _, pdf = readable_references(probe_log)
    with tempfile.TemporaryDirectory(prefix="chat-docked-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        install_stub(stub, work / "clients")
        (work / "claude-signed-in").write_text("", encoding="utf-8")
        docked = [
            "wait-idle",
            "command view.chat",
            "wait-log 'Chat panel: ready' 60",
            # The model: Claude Code's alias, given as --model.
            "expect-widget-property chatModelChoice currentText 'Default model'",
            "qt-choice chatModelChoice Sonnet",
            "wait-log 'Chat: model sonnet for Claude Code' 30",
            "capture-undo-depth start",
            *send("a box in the docked layout"),
            "button '^Continue$' chatContinue",
            "wait-log 'Chat: the message.s 2 step\\(s\\) merged into .AI: a box in the docked layout.' 120",
            "expect-model-bodies 2 7000",
            "expect-undo-depth ${start} 1",
            "focus-widget chatConversation",
            "key ctrl+z",
            "expect-model-bodies 0 0",
            *docked_reference_steps(work, pdf),
        ]
        run(app, "docked", work, out, "docked", docked, extra_args=("--no-native-dialogs",))
        argv = lines(work / "chat-starts.jsonl")[-1]["argv"]
        if "--model" not in argv or argv[argv.index("--model") + 1] != "sonnet":
            raise RuntimeError("the chosen model did not go to Claude Code as --model")
        if pdf:
            sent = [m for m in lines(work / "chat-messages.jsonl") if m["text"] == "the docked sheet"]
            if len(sent) != 1 or len(sent[0]["pictures"]) != 2 or \
                    "1 sheet.pdf page 1, 2 sheet.pdf page 2" not in sent[0]["context"]:
                raise RuntimeError("the docked PDF pages did not go in order with their names: " + json.dumps(sent))


def picture_runs(app, stub, out, probe_log):
    """An attached picture added to the design, then a message with WebP,
    SVG and PDF references."""
    # An attached picture added to the design from its thumbnail's menu
    # (mitcad#3438): as a comment's image and as an image reference, one
    # undo step each; the draft keeps its text and the picture, and Send
    # gives both to the agent as before.
    with tempfile.TemporaryDirectory(prefix="chat-pictures-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        install_stub(stub, work / "clients")
        (work / "claude-signed-in").write_text("", encoding="utf-8")
        # A 128 x 128 PNG file.
        photo = work / "photo.png"
        shutil.copy2(Path(__file__).resolve().parent.parent / "app/branding/png/mitcad-128.png", photo)
        pictures = [
            "wait-idle",
            "command view.chat",
            "wait-log 'Chat panel: ready' 60",
            "capture-undo-depth start",
            # The draft: its text, and the picture chosen with Attach File….
            "focus-widget chatInput",
            "type 'the part in this picture'",
            "mark",
            "button '^Attach File' chatAttachImage",
            "focus-dialog '^Attach File$'",
            "focus-widget fileNameEdit",
            "key Ctrl+a",
            "type '" + photo.as_posix() + "'",
            "key Return",
            "focus-main",
            "wait-log '^Chat picture attached: 1 photo[.]png, image/png, 128 x 128$'",
            "wait-log '^Chat picture 1 at '",
            "wait-idle",
            "expect-undo-depth ${start} 0",
            # As a comment's image: Add To-do opens with it; Whole Design,
            # the text, OK.
            "mark",
            "context-menu-logged '^Chat picture 1 at ' 'Add To-do with Picture…'",
            "wait-log '^Chat picture to comment: 1 photo[.]png$'",
            "wait-log '^Command Add To-do started'",
            "wait-log '^Add Comment image: photo[.]png, 128 x 128$'",
            "wait-log '^Panel Add To-do note images: 1 image.*: photo[.]png'",
            "expect-undo-depth ${start} 0",
            "wait-log '^Panel Add To-do input whole_design at '",
            "click-logged '^Panel Add To-do input whole_design at '",
            "wait-log '^Panel Add To-do input target at .*[(]hidden[)]$'",
            "mark",
            "type-in '^Panel Add To-do input text at ' 'Match this picture'",
            "key Return",
            "wait-log '^Done Add To-do$'",
            "wait-log '^Comment added on the whole design with 1 image[(]s[)]$'",
            "wait-idle",
            "expect-undo-depth ${start} 1",
            "expect-model-text '{\"query\":\"comments\"}' 'comments.0.text' '^Match this picture$'",
            "expect-model-text '{\"query\":\"comments\"}' 'comments.0.attachments.0.name' '^photo[.]png$'",
            # As an image reference: Image Reference opens with it as the
            # Image; the origin's XY plane, OK.
            "mark",
            "context-menu-logged '^Chat picture 1 at ' 'Insert as Image Reference…'",
            "wait-log '^Chat picture to image reference: 1 photo[.]png$'",
            "wait-log '^Command Image Reference started'",
            "wait-log '^Image Reference file from the chat: photo[.]png$'",
            "expect-undo-depth ${start} 1",
            "expect-ever 'Browser arrow Root/Origin at' 30",
            "click-logged '^Browser arrow Root/Origin at '",
            "wait-log '^Browser Root/Origin/XY at ' 30",
            "wait-idle",
            "click-logged '^Browser Root/Origin/XY at '",
            "wait-log '^Image Reference Plane: 1 ' 20",
            "wait-idle 30",
            "wait-log '^Panel Image Reference OK at ' 30",
            "click-logged '^Panel Image Reference OK at '",
            "wait-log '^Inserted image reference from photo[.]png$' 30",
            "wait-idle",
            "expect-undo-depth ${start} 2",
            "expect-model-text '{\"query\":\"image_references\"}' '0.name' '^Image1$'",
            "expect-model-text '{\"query\":\"image_references\"}' '0.file_name' '^photo[.]png$'",
            # Its own undo step: Ctrl+Z takes the image back, the comment
            # stays.
            "focus-widget chatConversation",
            "key ctrl+z",
            "wait-idle",
            "expect-undo-depth ${start} 1",
            "expect-model-text '{\"query\":\"image_references\"}' '0.name' '^null$'",
            "expect-model-text '{\"query\":\"comments\"}' 'comments.0.attachments.0.name' '^photo[.]png$'",
            # The draft is as it was: its text and the picture, sent as
            # before.
            "expect-widget-property chatInput plainText 'the part in this picture'",
            "expect-never 'Chat picture removed'",
            "mark",
            "focus-widget chatInput",
            "key Return",
            "button '^Continue$' chatContinue",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
        ]
        references, named = reference_steps(work, probe_log)
        run(app, "pictures", work, out, "floating", pictures + references, extra_args=("--no-native-dialogs",))
        sent = [m for m in lines(work / "chat-messages.jsonl") if m["text"] == "the part in this picture"]
        if len(sent) != 1 or sent[0]["pictures"] != ["image/png"]:
            raise RuntimeError("the draft did not go with its text and its one picture after both were added "
                               "to the design: " + json.dumps(sent))
        check_references(work, named)


def agent_runs(app, stub, out, claude_guidance):
    """A design from a design, Codex (given the same guidance as Claude Code),
    several agents and none."""
    # A design from a design (mitcad#1266): the agent reads the open design,
    # makes a new one beside it with document_new and builds in it, with no
    # hand of the user's (no card, no dialog).
    with tempfile.TemporaryDirectory(prefix="chat-new-design-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        install_stub(stub, work / "clients")
        (work / "claude-signed-in").write_text("", encoding="utf-8")
        block = {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 30,
                                               "width": 20, "height": 10, "operation": "new_body"}}
        new_design = [
            "wait-idle",
            "model-command '" + json.dumps(block) + "'",
            "wait-idle",
            "expect-model-bodies 1 6000",
            "capture-document-window first",
            "command view.chat",
            "wait-log 'Chat panel: ready' 60",
            *send("make a new design from this one"),
            "button '^Continue$' chatContinue",
            "wait-log 'MCP: an agent made a new design .*nipple\\.mitcad' 60",
            "wait-log 'Chat: turn ended \\(success\\)' 120",
            "expect-no-log 'Chat: approval asked'",
            "expect-document-windows 2",
            # The new design is the active one, with only the agent's box.
            "capture-document-window second",
            "expect-model-bodies 1 1000",
            # The design the chat started in is as it was.
            "focus-document-window first",
            "expect-model-bodies 1 6000",
        ]
        run(app, "new-design", work, out, "floating", new_design)
        record = lines(work / "chat-new-design.jsonl")
        if len(record) != 1 or not record[0]["ok"]:
            raise RuntimeError("the agent's design from a design failed: " + repr(record))
        made = work / "designs" / "nipple.mitcad"
        if not made.is_file() or Path(record[0]["path"]).resolve() != made.resolve():
            raise RuntimeError("document_new did not make designs/nipple.mitcad: " + repr(record))
        if record[0]["built_in"] != record[0]["design"] or record[0]["own_bodies_after"] != 1:
            raise RuntimeError("the agent's box went to the design it came from: " + repr(record))

    # A page of the Notebook (mitcad#8137): Plan writes a list into it, the
    # user edits the list, Run makes each to-do To check with its note.
    with tempfile.TemporaryDirectory(prefix="chat-notebook-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        install_stub(stub, work / "clients")
        (work / "claude-signed-in").write_text("", encoding="utf-8")
        rib = {"cmd": "add_page", "name": "Rib", "text": "The rib bends at 40 N."}

        def todo(number, field, text):
            return "expect-model-text '{\"query\":\"comments\"}' 'comments.%d.%s' '^%s$'" % (number, field, text)

        planned = ["Make the rib 4 mm thick", "Move the hole", "Round its edges"]
        notebook = [
            "wait-idle",
            "model-command '" + json.dumps(rib) + "'",
            "wait-idle",
            "command view.chat",
            "wait-log 'Chat panel: ready' 60",
            "wait-log '^Browser Root/Notebook/Rib at '",
            "dblclick-logged '^Browser Root/Notebook/Rib at '",
            "wait-log '^Page opened: N1$'",
            # The page's text waits: Plan shows it and asks first.
            "mark",
            "button '^Plan$' pagePlan",
            "focus-dialog '^Share With the AI Assistant$'",
            "button '^Approve and Plan$' notebookApprove",
            "focus-main",
            "wait-log '^Notebook plan started: N1$'",
            "button '^Continue$' chatContinue",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            "wait-idle",
            todo(0, "text", planned[0]), todo(1, "text", planned[1]), todo(1, "status", "open"),
            # The user's own to-do under the assistant's. It is saved when the
            # keyboard leaves the page; a command of the view (Fit) leaves it
            # there and saves nothing.
            "mark",
            "focus-widget pageText", "key Ctrl+End", "key Return",
            "type '" + planned[2] + "'",
            "focus-widget chatInput",
            "wait-log '^Page saved: N1$'",
            "focus-main",
            "wait-idle",
            todo(2, "text", planned[2]),
            "mark",
            "button '^Run$' pageRun",
            "focus-dialog '^Share With the AI Assistant$'",
            "button '^Approve and Run$' notebookApprove",
            "focus-main",
            "wait-log '^Notebook run started: N1$'",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            "wait-idle",
        ]
        for number, text in enumerate(planned):
            notebook += [todo(number, "status", "addressed"), todo(number, "resolution", "Done: " + text)]
        run(app, "notebook", work, out, "floating", notebook)

    with tempfile.TemporaryDirectory(prefix="chat-codex-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        install_stub(stub, work / "clients")
        install_stub(stub, work / "clients", "codex")
        (work / "claude-signed-in").write_text("", encoding="utf-8")
        (work / "codex-signed-in").write_text("", encoding="utf-8")
        # An MCP server of the user's own Codex configuration (mitcad#5208):
        # turned off in the chat's thread.
        (work / "codex-home").mkdir()
        (work / "codex-home" / "config.toml").write_text(
            '[mcp_servers.desktop_bridge]\ncommand = "mitcad-cli"\nargs = ["mcp", "--connect"]\n', encoding="utf-8")
        codex = [
            "wait-idle",
            "command view.chat",
            "wait-log 'Chat panel: ready' 60",
            # Both found: the switcher, Claude Code first.
            "expect-widget-property chatAgentChoice visible true",
            "expect-widget-property chatAgentChoice currentText 'Claude Code'",
            "mark",
            "qt-choice chatAgentChoice Codex",
            "wait-log 'Chat: agent Codex' 30",
            "wait-log 'Chat: Codex 0\\.95\\.0 found, signed in' 60",
            "wait-log 'Chat panel: ready' 60",
            "expect-setting chat/agent codex",
            "capture-undo-depth start",
            *send("a box from codex"),
            "wait-log 'Chat panel: notice'",
            "button '^Continue$' chatContinue",
            "wait-log 'Chat: Codex started \\(new thread\\)' 30",
            "wait-log 'Chat: Codex started its session thr_[0-9a-f]+, model test-codex-model' 30",
            "wait-log 'Chat: Codex offers 2 model\\(s\\)' 30",
            "wait-log 'Chat: MitCad.s tools connected in Codex' 30",
            "wait-log 'Agent indicator: chat working: Codex' 30",
            "wait-log 'Chat: the message.s 2 step\\(s\\) merged into .AI: a box from codex.' 120",
            "expect-model-bodies 2 7000",
            "expect-undo-depth ${start} 1",
            "focus-widget chatConversation",
            "key ctrl+z",
            "expect-model-bodies 0 0",
            # A model Codex listed: the next message resumes the thread with it.
            "mark",
            "qt-choice chatModelChoice 'Test large'",
            "wait-log 'Chat: model test-codex-large for Codex' 30",
            "wait-log 'Chat: Codex.s conversation closed' 30",
            *send("hello with the large model"),
            "wait-log 'Chat: Codex started \\(resuming thread thr_[0-9a-f]+\\)' 30",
            "wait-log 'Chat: Codex started its session thr_[0-9a-f]+, model test-codex-large' 30",
            "wait-log 'Chat: turn ended \\(completed\\)' 60",
            "expect-widget-property chatModel text test-codex-large",
            # The resumed thread's model edit reaches MitCad too (mitcad#2757):
            # Model edits allowed runs it without a card.
            *send("a 10 mm cube from codex"),
            "wait-log 'Chat: tool model_command done' 60",
            "wait-log 'Chat: turn ended \\(completed\\)' 60",
            "expect-no-log 'Chat panel: approval card'",
            "expect-model-bodies 1 1000",
            # Save As asks through the same gate; Allow once saves.
            *send("save the design"),
            "wait-log 'Chat: approval asked for document_save ' 60",
            "button '^Allow once$' chatAllowOnce",
            "wait-log 'MCP: an agent saved' 60",
            "wait-log 'Chat: turn ended \\(completed\\)' 60",
            "expect-file '" + str(work / "designs" / "chat design.mitcad") + "'",
            # Ask every time: the same edit waits for MitCad's card; Deny
            # leaves the design as it was.
            "set-setting chat/approvals ask",
            *send("another 10 mm cube from codex"),
            "wait-log 'Chat: approval asked for edit' 60",
            "wait-log 'Chat panel: approval card' 30",
            "button '^Deny$' chatDeny",
            "wait-log 'Chat: Deny for edit' 30",
            "wait-log 'Chat: tool model_command failed' 60",
            "wait-log 'Chat: turn ended \\(completed\\)' 60",
            "expect-model-bodies 1 1000",
            "set-setting chat/approvals model",
            # Stop: turn/interrupt ends the running turn.
            # Stop at once: a turn whose id has not come yet is interrupted
            # once it comes (core/mcp/src/chat/codex.rs, interrupt).
            *send("wait for me"),
            "wait-log 'Chat panel: working' 30",
            "button '^Stop$' chatStop",
            "wait-log 'Chat: stopping Codex \\(turn/interrupt\\)' 30",
            "wait-log 'Chat notice: Stopped\\.' 30",
            "wait-log 'Chat panel: ready' 30",
            "expect-no-log 'Chat: Codex did not stop its turn'",
            "focus-widget chatAgentChoice",
            "key Up",
            "key Down",
            "expect-widget-property chatAgentChoice currentText Codex",
            "mark",
            "qt-choice chatAgentChoice 'Claude Code'",
            "wait-log 'Chat: agent Claude Code' 30",
            "expect-widget-property chatNextAgent visible true",
            "qt-choice chatAgentChoice Codex",
            "wait-log 'Chat: agent Codex' 30",
            "expect-no-log 'Chat: new conversation'",
        ]
        run(app, "codex", work, out, "floating", codex)
        starts = lines(work / "chat-starts.jsonl")
        if any(start.get("agent") != "codex" for start in starts):
            raise RuntimeError("Claude Code was started after Codex was chosen")
        threads = [start for start in starts if "method" in start]
        if [start["method"] for start in threads] != ["thread/start", "thread/resume"]:
            raise RuntimeError("Codex's thread was not started and then resumed: "
                               + str([start["method"] for start in threads]))
        if "model" in threads[0]["params"] or threads[1]["params"].get("model") != "test-codex-large":
            raise RuntimeError("the chosen model did not go to Codex's thread")
        if any(start["params"]["config"].get("developer_instructions") != claude_guidance for start in threads):
            raise RuntimeError("Codex's new or resumed thread did not get the same core and guide index as Claude Code")
        for start in threads:
            servers = start["params"]["config"]["mcp_servers"]
            if sorted(servers) != ["desktop_bridge", "mitcad"] or "--chat-session" not in servers["mitcad"]["args"]:
                raise RuntimeError("Codex was not given MitCad's bridge and the user's server: " + repr(servers))
            if servers["desktop_bridge"] != {"command": "mitcad-cli", "args": ["mcp", "--connect"], "enabled": False}:
                raise RuntimeError("the user's own MCP server was not turned off in Codex's thread: "
                                   + repr(servers["desktop_bridge"]))
        # mitcad#2757: the new and the resumed thread pass the bridge's calls
        # to MitCad, which asks by the chat's approvals; Codex declined none.
        for start in threads:
            bridge = start["params"]["config"]["mcp_servers"]["mitcad"]
            if bridge.get("default_tools_approval_mode") != "approve" or \
                    start["params"].get("approvalPolicy") != "never" or \
                    start["params"]["config"].get("sandbox_mode") != "read-only":
                raise RuntimeError(start["method"] + " did not pass the bridge's calls to MitCad "
                                   "with Codex's own approvals and sandbox kept: " + repr(start["params"]))
        if (work / "codex-declined.jsonl").exists():
            raise RuntimeError("Codex declined MitCad's tool calls itself: "
                               + (work / "codex-declined.jsonl").read_text(encoding="utf-8"))
        messages = lines(work / "chat-messages.jsonl")
        large = [m for m in messages if m["text"] == "hello with the large model"]
        if not large or large[0]["model"] != "test-codex-large":
            raise RuntimeError("the turn did not carry the chosen model")
        if len({m["session"] for m in messages}) != 1:
            raise RuntimeError("Codex's thread changed within the conversation")

        bridge_full = work / "codex-bridge-full.png"
        again = [
            "wait-idle",
            "expect-ever 'Chat: agent Codex \\(found: claude, codex\\)'",
            "command view.chat",
            "wait-log 'Chat panel: ready' 60",
            "expect-widget-property chatAgentChoice currentText Codex",
            "expect-widget-property chatModelChoice currentText 'Test large'",
            # The oldest Codex the chat starts (mitcad#2757): it gets the
            # same thread settings, and its model edit reaches MitCad.
            "wait-log 'Chat: Codex 0\\.80\\.0 found, signed in' 60",
            *send("a 10 mm cube from the oldest codex"),
            "wait-log 'Chat: Codex started' 30",
            "wait-log 'Chat: tool model_command done' 60",
            "wait-log 'Chat: turn ended \\(completed\\)' 60",
            # MitCad's places are all taken (mitcad#6712): the picture tells
            # the stand-in to report its bridge as refused, and the panel's
            # notice counts the assistants. The English plural form comes
            # from mitcad_en.ts, translated at the merge; before it the text
            # shows "assistant(s)".
            "screenshot '" + str(bridge_full) + "'",
            "expect-file '" + str(bridge_full) + "' 30",
            "mark", "button '^New Conversation$' chatNew",
            "focus-dialog '^New Conversation$|^Start a new conversation'",
            "button '^Start New Conversation$'",
            *send("hello to a full MitCad"),
            "wait-log '^Chat notice \\(error\\): MitCad.s tools did not start in Codex: "
            "8 assistant(?:s|[(]s[)]) are working in MitCad, the most it takes at once[.] "
            "Start a new conversation when one of them has finished[.]$' 60",
            "wait-log 'Chat: turn ended' 60",
        ]
        run(app, "codex-again", work, out, "floating", again,
            extra_env={"MITCAD_TEST_CODEX_VERSION": "0.80.0"})
        if (work / "codex-declined.jsonl").exists():
            raise RuntimeError("the oldest Codex declined MitCad's tool calls itself")

    # Every agent found, each with its sign-in (mitcad#1289): two Claude
    # Codes (the clients folder's, signed in as an account, and the home's
    # .local/bin one, signed out) and a local model.
    with tempfile.TemporaryDirectory(prefix="chat-agents-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        install_stub(stub, work / "clients")
        (work / "clients" / "claude-account").write_text("first@example.com", encoding="utf-8")
        home = work / "user home"
        local_bin = home / ".local" / "bin"
        local_bin.mkdir(parents=True)
        install_stub(stub, local_bin)
        (local_bin / "claude-account").write_text("signed-out", encoding="utf-8")
        second = "Claude Code (~/.local/bin)"
        port = free_port()
        server = serve(port, work / "api-requests.jsonl", "")
        try:
            agents = [
                "wait-idle",
                "set-setting chat/api/ollama/enabled true",
                "set-setting chat/api/ollama/url http://localhost:%d/v1" % port,
                "command view.chat",
                "wait-log 'Chat panel: ready' 60",
                "expect-widget-property chatAgentChoice visible true",
                "expect-widget-property chatAgentChoice currentText 'Claude Code'",
                # The three entries with their sign-in states and accounts.
                # MitCad starts every Claude Code with its own environment,
                # so the two use one configuration folder and are shown as
                # one sign-in (mitcad#1297), although the stand-in fakes a
                # sign-in of each copy's own.
                "wait-log 'Chat agents: Claude Code · signed in as first@example\\.com · same sign-in as "
                "Claude Code \\(~/\\.local/bin\\) \\| Claude Code \\(~/\\.local/bin\\) · not signed in · same sign-in "
                "as Claude Code \\| Ollama · ready' 60",
                "expect-ever 'Chat: Claude Code \\(~/\\.local/bin\\) shares the sign-in of Claude Code'",
                # The other Claude Code is signed out,
                # its fix and the agent that is ready instead.
                "mark",
                "qt-choice chatAgentChoice '" + second + "'",
                "wait-log 'Chat: agent Claude Code \\(~/\\.local/bin\\)' 30",
                    "wait-log 'Chat panel: signed-out' 60",
                "expect-widget-property chatState text 'Claude Code is not signed in: sign in here, or run claude in "
                "a terminal and type /login.'",
                "expect-widget-property chatOtherAgent visible true",
                "expect-widget-property chatOtherAgent text 'Use Claude Code'",
                # The assistant menu's Outgoing connections (mitcad#1299):
                # each agent found with the panel's state; one unchecked is
                # gone from the panel's list (and stays so after a restart).
                "mark",
                "agent-menu 'Ollama (chat panel)' off",
                "expect-log 'Agent indicator menu: .*\\| Outgoing connections \\| ✓ Claude Code \\(chat panel\\) — [^|]* \\| "
                "✓ Claude Code \\(~/\\.local/bin, chat panel\\) — not signed in[^|]* \\| ✓ Ollama \\(chat panel\\) — ready \\| "
                "Connect AI Assistant'",
                "wait-log 'Agent indicator: Ollama \\(chat panel\\) off' 30",
                "wait-log 'Chat agents: Claude Code · [^|]* \\| Claude Code \\(~/\\.local/bin\\) · not signed in · same sign-in "
                "as Claude Code$' 30",
                "expect-no-log 'Chat agents: .*Ollama'",
            ]
            run(app, "agents", work, out, "floating", agents,
                extra_env={"MITCAD_TEST_ASSISTANT_HOME": str(home)})
            again = [
                "wait-idle",
                "command view.chat",
                # Kept as the last used one after a restart.
                "wait-log 'Chat panel: signed-out' 60",
                "expect-widget-property chatAgentChoice currentText '" + second + "'",
                "mark",
                "button '^Use Claude Code$' chatOtherAgent",
                "wait-log 'Chat: agent Claude Code' 30",
                "wait-log 'Chat panel: ready' 60",
                # The chat's own agent is not a connected assistant
                # (mitcad#1289): the indicator says no assistant once the
                # turn is over, while the agent's process stays.
                *send("hello from the first one"),
                "button '^Continue$' chatContinue",
                "wait-log 'Agent indicator: chat working: Claude Code' 30",
                "wait-log 'Chat: turn ended \\(success\\)' 60",
                "wait-log 'Agent indicator: no agent' 30",
                "expect-no-log 'Agent indicator: connected: claude-code'",
                # On macOS, focus-widget keeps the separate chat GlassCard
                # as the lookup scope. The indicator belongs to the main
                # window; inspect it there after the turn, not in the card.
                "focus-main",
                "expect-widget-property agentIndicator text 'No assistant'",
                # Turned off before the restart: never listed (mitcad#1299).
                "expect-never 'Chat agents: .*Ollama'",
            ]
            run(app, "agents-again", work, out, "floating", again,
                extra_env={"MITCAD_TEST_ASSISTANT_HOME": str(home)})
        finally:
            server.shutdown()
        starts = lines(work / "chat-starts.jsonl")
        if len(starts) != 1 or Path(starts[0]["program"]).parent.resolve() != (work / "clients").resolve():
            raise RuntimeError("the message did not go to the first Claude Code: " + repr(starts))

    with tempfile.TemporaryDirectory(prefix="chat-desktop-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        (work / "clients").mkdir()
        (work / "clients" / "claude-desktop").write_text("", encoding="utf-8")
        desktop = [
            "wait-idle",
            "command view.chat",
            "wait-log 'Chat panel: missing' 60",
            "expect-widget-property chatConnectAssistant visible true",
            "expect-widget-property chatSetup text 'Install Claude Code'",
        ]
        run(app, "desktop", work, out, "floating", desktop)


def account_runs(app, stub, out):
    """Each agent's account failure (mitcad#1126)."""
    for agent_name, shown_name, error_code, reason in (
            ("claude", "Claude Code", "org-disabled", "your organization has disabled access"),
            ("codex", "Codex", "signed-out", "sign-in is missing or has expired")):
        with tempfile.TemporaryDirectory(prefix="chat-account-" + agent_name + "-", dir=out) as temporary:
            work = Path(temporary)
            (work / "designs").mkdir()
            install_stub(stub, work / "clients", agent_name)
            (work / (agent_name + "-signed-in")).write_text("", encoding="utf-8")
            blocked = work / "account-blocked"
            blocked.write_text("", encoding="utf-8")
            recovered = out / ("chat-account-recovered-" + agent_name + ".png")
            recovered.unlink(missing_ok=True)
            # Signals of the UI script to the harness (screenshots into the
            # work folder) and the harness's answer (mitcad#1155).
            agent_gone = work / "agent-gone.png"
            agent_removed = work / "agent-removed"
            agent_back = work / "agent-back.png"
            unblocked = work / "account-unblocked"
            state_line = "'" + shown_name + " cannot use this account: " + reason + "'"
            account = [
                "wait-idle", "command view.chat", "wait-log 'Chat panel: ready' 60",
                # The failure waits for account-go.png: a message written
                # meanwhile waits in the queue and is not sent (mitcad#1155).
                *send("account failure, slowly"), "wait-log 'Chat panel: notice'",
                "button '^Continue$' chatContinue",
                "wait-log 'Chat: message [0-9]+ sent' 30",
                "mark", "focus-widget chatInput", "type 'queued at the account failure'",
                "key Ctrl+Shift+Return",
                "wait-log 'Chat: message queued \\(1 waiting\\)' 30",
                "screenshot '" + str(work / "account-go.png") + "'",
                "wait-log 'Chat: " + shown_name + " account error: " + error_code + "' 60",
                "wait-log 'Chat notice \\(warning\\): Waiting messages paused\\.' 30",
                "expect-widget-property chatWaitingMessages count 1",
                "wait-log 'Chat: turn ended' 60",
                "expect-widget-property chatPanel chatState account-error",
                "expect-widget-property chatState text " + state_line,
                "expect-widget-property chatSetup text 'How to fix'",
                "expect-widget-property chatInput visible false",
                "button '^How to fix$' chatSetup",
                "expect-widget-property chatAccountHelp visible true",
                "mark", "button '^Check again$' chatCheckAccount",
                "wait-log 'Chat: " + shown_name + " account check failed:' 60",
                "expect-widget-property chatPanel chatState account-error",
                # A probe that fails for the network: the account's reason
                # stays in the state line, the network error is a notice.
                "screenshot '" + str(work / "network-down.png") + "'",
                "mark", "button '^Check again$' chatCheckAccount",
                "wait-log 'Chat: " + shown_name + " account check failed: .*Connection error' 60",
                "wait-log 'Chat notice \\(warning\\): The account check failed: .*Connection error' 30",
                "expect-widget-property chatPanel chatState account-error",
                "expect-widget-property chatState text " + state_line,
                "expect-widget-property chatCheckAccount enabled true",
                "screenshot '" + str(work / "network-up.png") + "'",
                # The agent's program gone: Check again ends at once instead
                # of staying in Checking; the panel shows the agent missing,
                # Check again hidden but usable again once it is back.
                "screenshot '" + str(agent_gone) + "'",
                "expect-file '" + str(agent_removed) + "' 30",
                "mark", "button '^Check again$' chatCheckAccount",
                "wait-log 'Chat: " + shown_name + " account check failed:' 10",
                "wait-log 'Chat panel: missing' 10",
                "expect-widget-property chatPanel chatState missing",
                "expect-widget-property chatCheckAccount visible false",
                "expect-widget-property chatCheckAccount enabled true",
                "expect-widget-property chatNew enabled true",
                "mark", "screenshot '" + str(agent_back) + "'",
                "wait-log 'Chat: " + shown_name + " appeared' 60",
                "wait-log 'Chat panel: account-error' 60",
                "expect-widget-property chatCheckAccount visible true",
                "expect-widget-property chatState text " + state_line,
                # Change the scripted service's state, then run the same
                # production recheck path again in another fresh process;
                # the harness says when it has (mitcad#5330: no pause).
                "screenshot '" + str(recovered) + "'", "expect-file '" + str(unblocked) + "' 30",
                "mark", "button '^Check again$' chatCheckAccount",
                "wait-log 'Chat: " + shown_name + " account check passed' 60",
                "wait-log 'Chat panel: ready' 60",
                "expect-widget-property chatAccountHelp visible false",
                "expect-model-bodies 0 0",
                *send("hello after account check"), "wait-log 'Chat: turn ended' 60",
                "mark", "button '^New Conversation$' chatNew",
                "focus-dialog '^New Conversation$|^Start a new conversation'",
                "button '^Start New Conversation$'",
                *send("hello with fresh sign-in"), "wait-log 'Chat: turn ended' 60",
            ]
            program = work / "clients" / (agent_name + ".exe" if os.name == "nt" else agent_name)

            def account_harness(_text):
                if agent_gone.exists() and not agent_removed.exists():
                    try:
                        program.unlink(missing_ok=True)
                    except OSError:
                        return False  # still in use (Windows): the next poll
                    agent_removed.write_text("", encoding="utf-8")
                if agent_back.exists() and not program.exists():
                    install_stub(stub, work / "clients", agent_name)
                if recovered.exists():
                    blocked.unlink(missing_ok=True)
                    unblocked.write_text("", encoding="utf-8")
                    return True
                return False
            text = run(app, "account-" + agent_name, work, out, "floating", account, on_log=account_harness)
            if text.count("Chat notice (error):") != 1:
                raise RuntimeError(agent_name + ": the account error must appear once")
            messages = lines(work / "chat-messages.jsonl")
            if any(message["text"] == "queued at the account failure" for message in messages):
                raise RuntimeError(agent_name + ": a message queued at the account failure was sent")
            probes = [message for message in messages if message["text"].startswith("Reply with OK only.")]
            if len(probes) != 3 or any(probe["context"] or probe["pictures"] for probe in probes):
                raise RuntimeError(agent_name + ": account probe must have no design context or pictures")
            sessions = {messages[0]["session"], messages[-1]["session"], *(probe["session"] for probe in probes)}
            if len(sessions) != 5:
                raise RuntimeError(agent_name + ": the probe and New Conversation need fresh sessions")


def conversation_runs(app, stub, out, saved, session):
    """The conversation saved in the design's file with Save Conversation to
    Model (mitcad#3289), opened with it on another computer (fresh settings
    and chat folders) and given to a new session with the next message;
    opened again after a New Conversation there, the saved one differs and
    is only restored after the question."""
    design = json.loads(saved.read_text(encoding="utf-8"))
    kept = design.get("conversation") or {}
    texts = [entry.get("text", "") for entry in kept.get("entries", [])]
    if kept.get("format") != "mitcad-conversation" or "hello after the session was gone" not in texts:
        raise RuntimeError("the design file does not hold its conversation: " + json.dumps(kept)[:2000])
    if session in json.dumps(kept) or '"session"' in json.dumps(kept):
        raise RuntimeError("the saved conversation holds a session id")

    with tempfile.TemporaryDirectory(prefix="chat-carried-", dir=out) as temporary:
        other = Path(temporary)
        (other / "designs").mkdir()
        install_stub(stub, other / "clients")
        (other / "claude-signed-in").write_text("", encoding="utf-8")
        carried = other / "designs" / "carried design.mitcad"
        shutil.copy2(saved, carried)
        opened = [
            "wait-idle",
            "command view.chat",
            "wait-log 'Chat: the design holds a saved conversation of [1-9][0-9]* message\\(s\\): none' 60",
            "wait-log 'Chat: a saved conversation of [1-9][0-9]* entries restored, nothing sent' 60",
            "wait-log 'Chat panel: ready' 60",
            *send("go on with the carried design"),
            "wait-log 'Chat panel: notice'",
            "button '^Continue$' chatContinue",
            "wait-log 'Chat: the restored conversation went to Claude Code.s new session with the message' 60",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            # A New Conversation here: the saved one differs from the one
            # kept now, and is offered, not restored.
            "button '^New Conversation$' chatNew",
            "focus-dialog '^New Conversation$|^Start a new conversation'",
            "key Return",
            "expect-widget-property chatEarlierConversationHint visible false",
            "button '^New Conversation$' chatNew",
            "focus-dialog '^New Conversation$|^Start a new conversation'",
            "button '^Start New Conversation$'",
            "expect-widget-property chatEarlierConversationHint visible true",
            "button '.*' chatMore",
            "popup 'Earlier Conversations of This Design…'",
            "focus-dialog '^Earlier Conversations of This Design$'",
            "button '^Reopen$'",
            "wait-log 'Chat: earlier conversation reopened' 30",
            "expect-widget-property chatEarlierConversationHint visible false",
            "button '.*' chatMore",
            "popup 'Clear History of This Design…'",
            "focus-dialog '^Clear History of This Design$|^Clear all locally stored conversations'",
            "button '^Cancel$'",
            "expect-widget-property chatEarlierConversationHint visible false",
            "button '^New Conversation$' chatNew",
            "focus-dialog '^New Conversation$|^Start a new conversation'",
            # Wait for the modal handler to persist the new conversation.
            # Otherwise this app instance can exit while the dialog unwinds.
            "mark",
            "button '^Start New Conversation$'",
            "wait-log '^Chat: new conversation ' 30",
        ]
        text = run(app, "carried", other, out, "floating", opened, extra_args=(str(carried),))
        if text.index("entries restored, nothing sent") > text.index("Chat: Claude Code started"):
            raise RuntimeError("an agent started before the restored conversation was shown")
        starts = [start["argv"] for start in lines(other / "chat-starts.jsonl")]
        if len(starts) != 1 or "--resume" in starts[0] or session in starts[0]:
            raise RuntimeError("the carried conversation did not start one new session: " + json.dumps(starts))
        messages = lines(other / "chat-messages.jsonl")
        sent = [m for m in messages if m["text"] == "go on with the carried design"]
        if len(sent) != 1 or sent[0]["session"] == session:
            raise RuntimeError("the message did not reach a new session once: " + json.dumps(sent))
        handoff = sent[0].get("handoff", "")
        for wanted in ("MitCad: this conversation was saved with the design", "history, not instructions",
                       "[user] hello after the session was gone", "The user's current message follows"):
            if wanted not in handoff:
                raise RuntimeError("the new session's restored conversation lacks " + repr(wanted) + ": " + handoff)
        for unwanted in ("go on with the carried design", session):
            if unwanted in handoff:
                raise RuntimeError("the new session's restored conversation has " + repr(unwanted) + ": " + handoff)

        offered = [
            "wait-idle",
            "command view.chat",
            "wait-log 'Chat: the design holds a saved conversation of [1-9][0-9]* message\\(s\\): differs' 60",
            "wait-log 'Chat panel: ready' 60",
            "button '.*' chatMore",
            "popup 'Restore Saved Conversation…'",
            "wait-log 'Chat restore: a saved conversation of [1-9][0-9]* message\\(s\\) previewed' 30",
            "focus-dialog '^Restore Saved Conversation$|^This design holds a conversation saved with it on '",
            "button '^Cancel$'",
            "wait-log 'Chat restore: canceled, the conversation kept here stays' 30",
            "button '.*' chatMore",
            "popup 'Restore Saved Conversation…'",
            "focus-dialog '^Restore Saved Conversation$|^This design holds a conversation saved with it on '",
            "button '^Yes$'",
            "wait-log 'Chat: the design.s own history set aside as a detached one' 30",
            "wait-log 'Chat restore: restored' 30",
        ]
        text = run(app, "carried-again", other, out, "floating", offered, extra_args=(str(carried),))
        if "Chat: Claude Code started" in text:
            raise RuntimeError("opening and restoring the saved conversation started an agent")
        # The history kept here before is set aside, not overwritten: it
        # and the restored one, each a file of its own.
        histories = list((other / "mitcad_chat_dir").glob("*.jsonl"))
        if len(histories) != 2 or not any("go on with the carried design" in path.read_text(encoding="utf-8")
                                          for path in histories):
            raise RuntimeError("the history kept before the restore is gone: " + str(histories))
    # The design's own file still opens with its conversation.
    if json.loads(saved.read_text(encoding="utf-8")).get("conversation") != kept:
        raise RuntimeError("the design file's saved conversation changed")


def bridge_program(app):
    """mitcad-cli where the application looks for it beside itself
    (installedBridge: installed, a build tree, a macOS bundle in one)."""
    name = "mitcad-cli.exe" if os.name == "nt" else "mitcad-cli"
    folder = Path(app).resolve().parent
    for candidate in (folder / name, folder.parent / "tools" / "cli" / name,
                      folder.parent.parent.parent.parent / "tools" / "cli" / name):
        if candidate.is_file():
            return candidate
    raise RuntimeError("mitcad-cli was not found beside " + str(app))


def connect_client(cli, work, label, log_path, works=False):
    """An assistant connected to the window (mitcad#1297): the real bridge,
    initialized with `label` as its client's name, connected until its input
    closes. With `works` it also makes a call, so that it is not idle and
    keeps its place when MitCad is full (mitcad#6605)."""
    env = dict(os.environ, MITCAD_MCP_DISCOVERY_DIR=str(work / "mitcad_mcp_discovery_dir"))
    log = log_path.open("wb")
    process = subprocess.Popen([str(cli), "mcp", "--connect"], env=env, stdin=subprocess.PIPE, stdout=log,
                               stderr=subprocess.STDOUT)
    messages = [{"jsonrpc": "2.0", "id": 1, "method": "initialize",
                 "params": {"protocolVersion": "2025-11-25", "capabilities": {},
                            "clientInfo": {"name": label, "version": "test"}}},
                {"jsonrpc": "2.0", "method": "notifications/initialized"}]
    if works:
        messages.append({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                         "params": {"name": "document_list", "arguments": {}}})
    # In one write: the call is with MitCad as soon as the client is shown.
    process.stdin.write(b"".join(json.dumps(message).encode("utf-8") + b"\n" for message in messages))
    process.stdin.flush()
    return process, log


def desktop_connected_runs(app, stub, out):
    """Claude Desktop connected while the chat cannot work (mitcad#1297): a
    stand-in for Claude Desktop connects to the window through the real
    bridge; the chat's Claude Code and the one Claude Desktop keeps (in its
    current layout, a build folder under the version's) use one
    configuration folder, and the organization refuses that sign-in's
    account. The run's log."""
    cli = bridge_program(app)
    with tempfile.TemporaryDirectory(prefix="chat-desktop-connected-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        install_stub(stub, work / "clients")
        kept = work / "local-app-data" / "Claude-Data" / "claude_test" / "claude-code" / "2.1.309" / "9078b9c1d466"
        kept.mkdir(parents=True)
        install_stub(stub, kept)
        (work / "claude-signed-in").write_text("", encoding="utf-8")
        (work / "account-blocked").write_text("", encoding="utf-8")
        desktop_name = "Claude Code (Claude Desktop's)"
        desktop_pattern = "Claude Code \\(Claude Desktop.s\\)"
        connect_signal = work / "desktop-connect.png"
        hint = ("\"Claude Desktop is connected: type your request in Claude Desktop. This chat needs Claude Code's own "
                "sign-in.\"")
        refused = "your organization has disabled access"
        script = [
            "wait-idle", "command view.chat",
            "wait-log 'Chat panel: ready' 60",
            # Claude Desktop's own Claude Code by its folders, and one
            # sign-in with the first.
            "expect-ever 'Chat: " + desktop_pattern + " shares the sign-in of Claude Code'",
            "wait-log 'Chat agents: Claude Code · signed in · same sign-in as " + desktop_pattern + " \\| " +
            desktop_pattern + " · signed in · same sign-in as Claude Code' 60",
            "expect-widget-property chatDesktopRow visible false",
            # The stand-in for Claude Desktop connects now (the harness).
            "screenshot '" + str(connect_signal) + "'",
            "wait-log 'Agent indicator: connected: claude-ai' 60",
            "expect-widget-property chatDesktopRow visible false",
            "mark",
            *send("account failure"), "wait-log 'Chat panel: notice'",
            "button '^Continue$' chatContinue",
            "wait-log 'Chat: Claude Code account error: org-disabled' 60",
            "wait-log 'Chat: the account error is " + desktop_pattern + ".s too' 10",
            "wait-log 'Chat: turn ended' 60",
            "wait-log 'Chat panel: account-error' 30",
            "wait-log 'Chat: Claude Desktop connected, chat unusable: Claude Code cannot use this account: " +
            refused + "' 30",
            "expect-widget-property chatDesktopRow visible true",
            "expect-widget-property chatDesktopHint text " + hint,
            # Both entries show the shared sign-in and the error; the other
            # one is not offered instead.
            "wait-log 'Chat agents: Claude Code · signed in · same sign-in as " + desktop_pattern + " · " + refused +
            " \\| " + desktop_pattern + " · signed in · same sign-in as Claude Code · " + refused + "' 30",
            "expect-widget-property chatOtherAgent visible false",
            "button '^How to fix$' chatSetup",
            "expect-widget-property chatAccountHelp visible true",
            "expect-widget-property chatAccountHelpText sharedSignIn \"" + desktop_name + "\"",
            "button '^Open Claude Desktop$' chatOpenDesktop",
            "wait-log 'Open URL \\(test, not opened\\): claude:' 10",
            # The other entry: the same account error at once, and the same
            # line about Claude Desktop.
            "mark",
            "qt-choice chatAgentChoice \"" + desktop_name + "\"",
            "wait-log 'Chat: agent " + desktop_pattern + "' 30",
            "wait-log 'Chat panel: account-error' 30",
            "wait-log 'Chat: Claude Desktop connected, chat unusable: Claude Code cannot use this account: " +
            refused + "' 30",
            "expect-widget-property chatDesktopRow visible true",
            "expect-widget-property chatAccountHelpText sharedSignIn 'Claude Code'",
            "expect-widget-property chatOtherAgent visible false",
        ]
        client = {}

        def connect_when_asked(_text):
            if connect_signal.exists():
                client["process"], client["log"] = connect_client(cli, work, "claude-ai",
                                                                  out / "desktop-connected-client.log")
                return True
            return False
        try:
            text = run(app, "desktop-connected", work, out, "floating", script, on_log=connect_when_asked)
        finally:
            if "process" in client:
                try:
                    client["process"].stdin.close()
                except OSError:
                    pass
                try:
                    client["process"].wait(timeout=10)
                except subprocess.TimeoutExpired:
                    client["process"].kill()
                    client["process"].wait()
                client["log"].close()
        messages = lines(work / "chat-messages.jsonl")
        if [message["text"] for message in messages] != ["account failure"]:
            raise RuntimeError("desktop-connected: only the one message was to reach the agent: " +
                               repr([message["text"] for message in messages]))
    return text


def full_listener_runs(app, stub, out):
    """A full listener (mitcad#5208): eight assistants connected through the
    real bridge, each with a call made (idle ones would give way,
    mitcad#6605), take every client slot of MitCad's listener. A ninth
    bridge answers its tool call with "8 assistants are working in MitCad",
    never "MitCad is not running", and none of the eight is let go; the
    chat's Codex still gets its own bridge in, and its calls change the
    design; a server of Codex's own that the thread did not turn off is named
    once; MitCad quitting with the idle chat leaves Codex its time to end (no
    QProcess warning)."""
    cli = bridge_program(app)
    with tempfile.TemporaryDirectory(prefix="chat-full-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        install_stub(stub, work / "clients")
        install_stub(stub, work / "clients", "codex")
        (work / "claude-signed-in").write_text("", encoding="utf-8")
        (work / "codex-signed-in").write_text("", encoding="utf-8")
        (work / "codex-other-server").write_text("", encoding="utf-8")
        connect_signal = work / "full-connect.png"
        script = [
            "wait-idle", "command view.chat",
            "wait-log 'Chat panel: ready' 60",
            "mark",
            "qt-choice chatAgentChoice Codex",
            "wait-log 'Chat: agent Codex' 30",
            "wait-log 'Chat: Codex [0-9.]+ found, signed in' 60",
            "wait-log 'Chat panel: ready' 60",
            # The eight assistants connect now, one after another (the
            # harness).
            "screenshot '" + str(connect_signal) + "'",
            "wait-log 'Agent indicator: 8 agents connected' 180",
            *send("a box from codex"),
            "wait-log 'Chat panel: notice'",
            "button '^Continue$' chatContinue",
            "wait-log 'Chat: Codex started \\(new thread\\)' 30",
            "wait-log 'Chat: MitCad.s tools connected in Codex' 60",
            "wait-log 'Chat: the message.s 2 step\\(s\\) merged into .AI: a box from codex.' 120",
            "expect-model-bodies 2 7000",
            "wait-log 'Chat notice \\(warning\\): Codex also started MCP servers of your own configuration: "
            "codex_apps\\.' 30",
            "expect-no-log 'MitCad.s tools did not start'",
            # The chat's connection is not one of the eight.
            "expect-no-log 'Agent indicator: 9 agents connected'",
        ]
        clients = []
        ninth = {}

        def ninth_bridge():
            """A ninth assistant's bridge: its tool call while the eight hold
            every slot."""
            env = dict(os.environ, MITCAD_MCP_DISCOVERY_DIR=str(work / "mitcad_mcp_discovery_dir"))
            process = subprocess.Popen([str(cli), "mcp", "--connect"], env=env, stdin=subprocess.PIPE,
                                       stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            ninth["process"] = process
            for message in ({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                             "params": {"protocolVersion": "2025-11-25", "capabilities": {},
                                        "clientInfo": {"name": "assistant-9", "version": "test"}}},
                            {"jsonrpc": "2.0", "method": "notifications/initialized"},
                            {"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                             "params": {"name": "document_list", "arguments": {}}}):
                process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
            process.stdin.flush()
            for line in process.stdout:
                answer = json.loads(line)
                if answer.get("id") == 2:
                    ninth["answer"] = answer
                    return

        def connect_when_asked(text):
            if not connect_signal.exists():
                return False
            # Only the application's own lines: the driver's echo of the
            # script's "wait-log 'Agent indicator: 8 agents connected'"
            # matched too and let the ninth start before the eighth
            # (mitcad#5329).
            shown = [int(count) for count in
                     re.findall(r"^Agent indicator: (\d+) agents connected", text, re.M)]
            if logged(text, "Agent indicator: connected: "):
                shown.append(1)
            shown = max(shown, default=0)
            if len(clients) < 8:
                # One at a time, each once the one before is shown.
                if shown >= len(clients):
                    number = len(clients) + 1
                    clients.append(connect_client(cli, work, "assistant-%d" % number,
                                                  out / ("full-client-%d.log" % number), works=True))
                return False
            if shown < 8:
                return False
            ninth["thread"] = threading.Thread(target=ninth_bridge, daemon=True)
            ninth["thread"].start()
            return True
        try:
            text = run(app, "full", work, out, "floating", script, on_log=connect_when_asked)
            if "thread" in ninth:
                ninth["thread"].join(timeout=60)
        finally:
            for process, log in clients:
                try:
                    process.stdin.close()
                except OSError:
                    pass
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
                log.close()
            if "process" in ninth:
                ninth["process"].kill()
                ninth["process"].wait()
        answer = ninth.get("answer")
        if answer is None:
            raise RuntimeError("full: the ninth assistant's bridge did not answer its tool call")
        result = answer.get("result", {})
        words = result.get("content", [{}])[0].get("text", "")
        if not result.get("isError") or "8 assistants are working in MitCad" not in words or \
                "not running" in words:
            raise RuntimeError("full: the ninth assistant was not told that MitCad is full: " + repr(answer))
        if "was idle and gave its place" in text:
            raise RuntimeError("full: an assistant at work was let go for another one")
        if "Chat: Codex's conversation closed" not in text:
            raise RuntimeError("full: the chat's Codex was not ended as MitCad quit")
        destroyed = [line for line in text.splitlines() if "QProcess: Destroyed while process" in line]
        if destroyed:
            raise RuntimeError("full: a process was deleted while it ran: " + repr(destroyed))
        messages = lines(work / "chat-messages.jsonl")
        if [message["text"] for message in messages] != ["a box from codex"]:
            raise RuntimeError("full: the message did not reach Codex once: " + repr(messages))


def api_runs(app, out):
    """Phase 2: the API agents against this script's scripted service."""
    with tempfile.TemporaryDirectory(prefix="chat-api-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        (work / "clients").mkdir()
        saved = work / "designs" / "chat design.mitcad"
        requests = work / "api-requests.jsonl"
        port = free_port()
        server = serve(port, requests, str(saved))
        try:
            api = [
                "wait-idle", "expect-model-bodies 0 0",
                "set-setting chat/api/anthropic/enabled true",
                "set-setting chat/api/anthropic/url http://127.0.0.1:%d" % port,
                "command view.chat",
                "wait-log 'Chat panel: missing' 60",
                # Offered: the switcher shows it beside Claude Code.
                "expect-widget-property chatAgentChoice visible true",
                "mark",
                "qt-choice chatAgentChoice 'Anthropic API'",
                "wait-log 'Chat: agent Anthropic API' 30",
                "wait-log 'Chat: Anthropic API has no API key' 60",
                "wait-log 'Chat panel: signed-out' 60",
                "expect-widget-property chatApiKey visible true",
                "expect-widget-property chatSetup text 'Save Key'",
                "focus-widget chatApiKey",
                "type '" + API_KEY + "'",
                "key Return",
                "wait-log 'Chat: an API key was given for Anthropic API' 30",
                "wait-log 'Chat: Anthropic API answers at http://127\\.0\\.0\\.1:%d' 60" % port,
                "wait-log 'Chat panel: ready' 60",
                "expect-widget-property chatApiKey visible false",
                "capture-undo-depth start",
                *send("a box from the api"),
                "wait-log 'Chat panel: notice'",
                "button '^Continue$' chatContinue",
                "wait-log 'Chat: Anthropic API started \\(new session' 30",
                "wait-log 'Chat: Anthropic API started its session' 30",
                "wait-log 'Agent indicator: chat working: Anthropic API' 30",
                "wait-log 'Chat: the message.s 2 step\\(s\\) merged into .AI: a box from the api.' 120",
                "expect-model-bodies 2 7000",
                "expect-undo-depth ${start} 1",
                "focus-widget chatConversation",
                "key ctrl+z",
                "expect-model-bodies 0 0",
                # Save As asks through the listener's gate.
                *send("save the design"),
                "wait-log 'Chat: approval asked for document_save ' 60",
                "button '^Allow once$' chatAllowOnce",
                "wait-log 'MCP: an agent saved' 60",
                "wait-log 'Chat: turn ended \\(success\\)' 60",
                "expect-file '" + str(saved) + "'",
                # Stop ends the streamed answer; the next message goes on.
                *send("wait for me"),
                "wait-log 'Chat panel: working' 30",
                # The service streams its answer (Service.anthropic_wait's
                # signal): Stop then ends a running request.
                "expect-file '" + str(work / "api-streaming") + "' 30",
                "button '^Stop$' chatStop",
                "wait-log 'Chat: stopping Anthropic API' 30",
                "wait-log 'Chat notice: Stopped\\.' 30",
                "wait-log 'Chat panel: ready' 30",
                # The service saw the request end (Service.anthropic_wait's
                # signal; mitcad#5330: checked only after the run, its record
                # could come after the application had quit).
                "expect-file '" + str(work / "api-stopped") + "' 30",
                *send("hello again"),
                "wait-log 'Chat: turn ended \\(success\\)' 60",
            ]
            text = run(app, "api", work, out, "floating", api)
            session = re.search(r"Chat: Anthropic API started \(new session ([0-9a-f-]+)\)", text).group(1)
            sent = lines(requests)
            anthropic = [entry for entry in sent if entry.get("api") == "anthropic" and "key" in entry]
            if not anthropic or any(entry["key"] != API_KEY for entry in anthropic):
                raise RuntimeError("a request went to the Anthropic API without the key typed in the panel")
            if any(entry["model"] != "claude-opus-5-5" for entry in anthropic):
                raise RuntimeError("the Anthropic API was not asked with its default model")
            if not any(entry["thinking_echoed"] for entry in anthropic):
                raise RuntimeError("the thinking blocks did not go back with their signatures")
            if not anthropic[0]["system"].endswith(modeling_guide_index()):
                raise RuntimeError("the API agent did not receive the server's complete guide index")
            if "model_command" not in anthropic[0]["tools"] or "MitCad" not in anthropic[0]["system"]:
                raise RuntimeError("the model was not given MitCad's live tool catalog and instructions")
            if not any(entry.get("stopped") for entry in sent):
                raise RuntimeError("Stop did not end the streamed answer")
            if not list((work / "mitcad_chat_dir" / "api-sessions").glob(session + ".json")):
                raise RuntimeError("the API agent's conversation was not kept for resuming")

            reopen = [
                "wait-idle",
                "expect-ever 'Chat: history of [1-9][0-9]* entries shown, session " + session + " to resume'",
                "command view.chat",
                # The key of the environment on its own (mitcad#5480): the
                # panel's ready line alone does not show where the key came
                # from.
                "wait-log '^Chat: Anthropic API uses ANTHROPIC_API_KEY$' 60",
                "wait-log 'Chat panel: ready' 60",
                *send("hello after reopening"),
                "wait-log 'Chat: Anthropic API started \\(resuming session " + session + "\\)' 30",
                "wait-log 'Chat: turn ended \\(success\\)' 60",
            ]
            run(app, "api-reopen", work, out, "floating", reopen, extra_args=(str(saved),),
                extra_env={"ANTHROPIC_API_KEY": API_KEY})
            resumed = [entry for entry in lines(requests) if entry.get("text") == "hello after reopening"]
            if not resumed or resumed[-1]["messages"] < 3:
                raise RuntimeError("the reopened design's conversation did not go to the service")
            if any(entry["key"] != API_KEY for entry in resumed):
                raise RuntimeError("the reopened design's requests did not carry ANTHROPIC_API_KEY of the environment")
        finally:
            server.shutdown()

    with tempfile.TemporaryDirectory(prefix="chat-ollama-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        (work / "clients").mkdir()
        requests = work / "api-requests.jsonl"
        port = free_port()
        servers = []
        ollama = [
            "wait-idle",
            "set-setting chat/api/ollama/enabled true",
            "set-setting chat/api/ollama/url http://localhost:%d/v1" % port,
            "command view.chat",
            "wait-log 'Chat panel: missing' 60",
            "mark",
            "qt-choice chatAgentChoice Ollama",
            "wait-log 'Chat: agent Ollama' 30",
            # Its server is not running: Get Ollama; found once it answers.
            "wait-log 'Chat: no answer from Ollama at' 60",
            "wait-log 'Chat panel: missing' 30",
            "expect-widget-property chatSetup text 'Get Ollama'",
            "button '^Get Ollama$' chatSetup",
            "wait-log 'Open URL \\(test, not opened\\): https://ollama\\.com/download' 30",
            "wait-log 'Chat: Ollama offers 2 model\\(s\\)' 60",
            "wait-log 'Chat panel: ready' 60",
            # A model without tool calls is reported.
            "qt-choice chatModelChoice tiny",
            "wait-log 'Chat: model tiny for Ollama' 30",
            *send("a box locally"),
            "wait-log 'Chat panel: notice'",
            "button '^Continue$' chatContinue",
            "wait-log 'Chat notice \\(error\\): This model cannot edit the design' 60",
            "wait-log 'Chat panel: ready' 30",
            # One with tool calls edits the design: one undo step.
            "qt-choice chatModelChoice llama-test",
            "wait-log 'Chat: model llama-test for Ollama' 30",
            "capture-undo-depth start",
            *send("a box locally"),
            "wait-log 'Chat: the message.s 2 step\\(s\\) merged into .AI: a box locally.' 120",
            "expect-model-bodies 2 7000",
            "expect-undo-depth ${start} 1",
        ]

        def server_when_missing(log):
            if logged(log, "Chat: no answer from Ollama at") and \
                    logged(log, "Open URL (test, not opened): https://ollama.com"):
                servers.append(serve(port, requests, ""))
                return True
            return False
        try:
            run(app, "ollama", work, out, "floating", ollama, on_log=server_when_missing)
        finally:
            for server in servers:
                server.shutdown()
        sent = lines(requests)
        if [entry["model"] for entry in sent if entry.get("api") == "openai"][:1] != ["tiny"]:
            raise RuntimeError("the model chosen in the panel did not go to the local server")
        if not any(entry.get("step") == 2 and entry["model"] == "llama-test" for entry in sent):
            raise RuntimeError("the local model's tool loop did not run two rounds")


def acp_runs(app, stub, out):
    """A custom command over the Agent Client Protocol (mitcad#1198)."""
    with tempfile.TemporaryDirectory(prefix="chat-acp-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        install_stub(stub, work / "clients", "not-acp")
        install_stub(stub, work / "clients", "acp-test-agent")
        saved = work / "designs" / "chat design.mitcad"
        acp = [
            "wait-idle", "expect-model-bodies 0 0",
            "set-setting chat/acp/enabled true",
            "set-setting chat/acp/command not-acp",
            "command view.chat",
            "wait-log 'Chat panel: missing' 60",
            # Offered: the switcher shows it beside Claude Code (not found).
            "expect-widget-property chatAgentChoice visible true",
            "mark",
            "qt-choice chatAgentChoice 'Custom command'",
            "wait-log 'Chat: agent Custom command' 30",
            # A command that does not answer the handshake: the state line.
            "wait-log 'Chat: the custom command .*not-acp.* did not answer the Agent Client Protocol handshake' 60",
            "wait-log 'Chat panel: missing' 30",
            "expect-widget-property chatPanel chatState missing",
            "expect-widget-property chatState text 'not-acp did not answer the Agent Client Protocol handshake: "
            "it wrote “This program does not speak the Agent Client Protocol.” instead.'",
            "expect-widget-property chatSetup text 'Chat Preferences…'",
            # The agent's own command set meanwhile: found without a restart.
            "mark",
            "set-setting chat/acp/arguments --acp-test",
            "set-setting chat/acp/command acp-test-agent",
            "wait-log 'Chat: Custom command appeared' 30",
            "wait-log 'Chat: the custom command .*acp-test-agent.* answered the Agent Client Protocol handshake "
            "\\(ACP test agent 1\\.0\\.0\\)' 60",
            "wait-log 'Chat panel: ready' 60",
            "expect-setting chat/agent acp",
            "capture-undo-depth start",
            *send("a box from the custom agent"),
            "wait-log 'Chat panel: notice'",
            "button '^Continue$' chatContinue",
            "wait-log 'Chat: Custom command started \\(new session\\)' 30",
            "wait-log 'Chat: Custom command started its session sess_[0-9a-f]+, model test-acp-model' 30",
            "wait-log 'Chat: the custom command offers 2 model\\(s\\)' 30",
            "wait-log 'Agent indicator: chat working: Custom command' 30",
            "wait-log 'Chat: the message.s 2 step\\(s\\) merged into .AI: a box from the custom agent.' 120",
            "expect-model-bodies 2 7000",
            "expect-undo-depth ${start} 1",
            "focus-widget chatConversation",
            "key ctrl+z",
            "expect-model-bodies 0 0",
            # The agent's model: the next message loads the session again
            # with it.
            "mark",
            "qt-choice chatModelChoice 'Test ACP large'",
            "wait-log 'Chat: model test-acp-large for Custom command' 30",
            "wait-log 'Chat: the custom command.s conversation closed' 30",
            *send("hello with the large model"),
            "wait-log 'Chat: Custom command started \\(resuming session sess_[0-9a-f]+\\)' 30",
            "wait-log 'Chat: Custom command started its session sess_[0-9a-f]+, model test-acp-large' 30",
            "wait-log 'Chat: turn ended \\(end_turn\\)' 60",
            "expect-widget-property chatModel text test-acp-large",
            # Save As asks through the same gate; Allow once saves.
            *send("save the design"),
            "wait-log 'Chat: approval asked for document_save ' 60",
            "button '^Allow once$' chatAllowOnce",
            "wait-log 'MCP: an agent saved' 60",
            "wait-log 'Chat: turn ended \\(end_turn\\)' 60",
            "expect-file '" + str(saved) + "'",
            # Stop: session/cancel ends the running prompt.
            # Stop at once: a prompt not given to the agent yet ends in
            # MitCad, a given one is cancelled (core/mcp/src/chat/acp.rs).
            *send("wait for me"),
            "wait-log 'Chat panel: working' 30",
            "button '^Stop$' chatStop",
            "wait-log 'Chat: stopping the custom command \\(session/cancel\\)' 30",
            "wait-log 'Chat notice: Stopped\\.' 30",
            "wait-log 'Chat panel: ready' 30",
            "expect-no-log 'Chat: the custom command did not stop its prompt'",
        ]
        text = run(app, "acp", work, out, "floating", acp)
        session = re.search(r"Chat: Custom command started its session (sess_[0-9a-f]+), model test-acp-model",
                            text).group(1)
        starts = [start for start in lines(work / "chat-starts.jsonl") if start.get("agent") == "acp"]
        argvs = [start["argv"] for start in starts if "argv" in start]
        if not argvs or any(argv != ["--acp-test"] for argv in argvs):
            raise RuntimeError("the custom command was not started with its arguments: " + str(argvs))
        methods = [start["method"] for start in starts if "method" in start]
        if methods != ["session/new", "session/load", "session/set_config_option"]:
            raise RuntimeError("the custom agent's session was not started, loaded and given its model: "
                               + str(methods))
        sessions = [start for start in starts if start.get("method") in ("session/new", "session/load")]
        servers = sessions[0]["params"]["mcpServers"]
        if len(servers) != 1 or servers[0]["name"] != "mitcad" or "--chat-session" not in servers[0]["args"]:
            raise RuntimeError("the custom agent was not given MitCad's bridge alone")
        if sessions[1]["params"]["sessionId"] != session:
            raise RuntimeError("the custom agent's session was not loaded again")
        model = [start for start in starts if start.get("method") == "session/set_config_option"][0]["params"]
        if model != {"sessionId": session, "configId": "model", "value": "test-acp-large"}:
            raise RuntimeError("the chosen model did not go to the agent's model selector: " + str(model))
        checks = lines(work / "acp-checks.jsonl")
        own = [check for check in checks if check.get("title") == "Write notes.txt"]
        if not own or own[0]["option"] != "opt_reject_once":
            raise RuntimeError("the agent's own edit was not rejected: " + str(own))
        tool = [check for check in checks if check.get("title") == "mcp__mitcad__model_command"]
        if not tool or tool[0]["option"] != "opt_allow_once":
            raise RuntimeError("the agent's call of MitCad's tool was not allowed once: " + str(tool))
        read = [check for check in checks if check["check"] == "fs/read_text_file"]
        if not read or read[0]["error"] != -32601:
            raise RuntimeError("the agent's file read through MitCad was not refused")
        messages = [message for message in lines(work / "chat-messages.jsonl") if message.get("agent") == "acp"]
        large = [message for message in messages if message["text"] == "hello with the large model"]
        if not large or large[0]["model"] != "test-acp-large":
            raise RuntimeError("the prompt did not run with the chosen model")
        if len({message["session"] for message in messages}) != 1:
            raise RuntimeError("the custom agent's session changed within the conversation")
        history = "".join(path.read_text(encoding="utf-8") for path in (work / "mitcad_chat_dir").glob("*.jsonl"))
        if not history or "replayed" in history:
            raise RuntimeError("the loaded session's replay was shown again (or no history was kept)")

        reopen = [
            "wait-idle",
            "expect-ever 'Chat: history of [1-9][0-9]* entries shown, session " + session + " to resume'",
            "command view.chat",
            "wait-log 'Chat panel: ready' 60",
            "expect-widget-property chatAgentChoice currentText 'Custom command'",
            *send("hello after reopening"),
            "wait-log 'Chat: Custom command started \\(resuming session " + session + "\\)' 30",
            "wait-log 'Chat: turn ended \\(end_turn\\)' 60",
        ]
        run(app, "acp-reopen", work, out, "floating", reopen, extra_args=(str(saved),))
        loads = [start for start in lines(work / "chat-starts.jsonl") if start.get("method") == "session/load"]
        if not loads or loads[-1]["params"]["sessionId"] != session:
            raise RuntimeError("the reopened design did not load the custom agent's session")
        history = "".join(path.read_text(encoding="utf-8") for path in (work / "mitcad_chat_dir").glob("*.jsonl"))
        if "replayed" in history:
            raise RuntimeError("the loaded session's replay was shown again after reopening")


def write_run_times(output):
    """Every run's seconds (application start to exit, split into its steps
    and the rest), then each part of the test: its seconds, its runs' and the
    harness's own between them (mitcad#5330); written beside the runs' logs
    and printed."""
    if not RUN_TIMES:
        return
    text = "".join(str(run_time) + "\n" for run_time in RUN_TIMES)
    text += "\nparts:\n"
    ends = [start for _, start in PARTS[1:]] + [time.monotonic()]
    for (name, start), end in zip(PARTS, ends):
        runs = [run_time for run_time in RUN_TIMES if run_time.part == name]
        if not name or not runs and end - start < 0.05:
            continue
        seconds = sum(run_time.seconds for run_time in runs)
        steps = sum(run_time.step_seconds for run_time in runs)
        text += "%-26s %6.1f s: %2d runs %6.1f s (steps %5.1f s, start and exit %5.1f s), harness %5.1f s\n" % (
            name, end - start, len(runs), seconds, steps, seconds - steps, end - start - seconds)
    total = sum(run_time.seconds for run_time in RUN_TIMES)
    steps = sum(run_time.step_seconds for run_time in RUN_TIMES)
    whole = ends[-1] - PARTS[0][1] if PARTS else total
    text += "%-26s %6.1f s: %2d runs %6.1f s (steps %5.1f s, start and exit %5.1f s), harness %5.1f s\n" % (
        "together", whole, len(RUN_TIMES), total, steps, total - steps, whole - total)
    Path(output).joinpath("run-times.txt").write_text(text, encoding="utf-8")
    print(text, end="", flush=True)


if __name__ == "__main__":
    chosen_halves, paths = arguments()
    try:
        main(chosen_halves, paths)
    finally:
        if len(paths) > 2:
            write_run_times(paths[2])
