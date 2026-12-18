# SPDX-License-Identifier: MIT
# check-all sources: app/agent app/tests/chat_test_agent.cpp app/framework/TestDriverAssistant.cpp
# check-all sources: core/mcp/src/chat core/ffi/src/chat.rs tools/ui-chat-test.py tools/ui-chat-hangul-test.py
"""Korean in the chat panel (mitcad#4011): Korean prompts and Hangul answers
pass the chat both ways unchanged, byte for byte, and show with a glyph for
every character, with each kind of agent a user can configure. The real UI
in the Korean interface, the real live MCP server and bridge, the scripted
test agent (app/tests/chat_test_agent.cpp) in place of Claude Code, Codex
and a custom command, and a scripted model service of this script's own in
place of the Anthropic API and a local model's server (no AI).

The agent answers a message with a fixed Korean text, an empty line and the
message as it got it (the stub's chat-reply.txt), streamed in pieces of
three characters; every line it writes, and every event the service sends,
is split inside the UTF-8 bytes of a Hangul character and written in two
parts a moment apart, so that MitCad has to join bytes before it reads
characters. The messages hold Hangul syllables, a word in decomposed jamo
(which no step may compose), compatibility jamo, full-width brackets, a
dash, digits and Latin letters.

Runs, each an application of its own with private settings, data,
discovery and chat folders, all with MITCAD_LANGUAGE=ko:

  claude    a Korean message typed; a second one composed through the
            input method (the syllables built from their jamo, each
            committed as a Korean input method commits it, Enter after the
            last commit); a third that adds two boxes as one undo step named
            after its Korean words; a fourth that saves the design into a
            folder and a file named in Hangul (the approval card names the
            file). The agent got each message exactly as typed; the panel's
            rows hold each message and each answer exactly as sent, read as
            they were written once the answer's Markdown is drawn, with a
            glyph for every character; the stored history keeps them exactly
  reopen    the saved design opened again by its Hangul path: the panel
            shows the same rows, and a Korean follow-up reaches the resumed
            session exactly
  replaced  the agent's own session gone (mitcad#2927): the new session gets
            the earlier Korean messages and answers exactly in its handoff
  codex     Codex through its app server: the Korean message and answer
  acp       a custom command over the Agent Client Protocol: the same
  api       the Anthropic API: the message reaches the service exactly as
            JSON over HTTP, and its streamed Korean answer shows exactly
  local     a local model's OpenAI-compatible server: the same

The glyph check needs a font with Hangul (fonts-noto-cjk on Debian and
Ubuntu); without one on Linux it is left out with a note. Characters of
decomposed jamo are only noted when a font lacks them: a system's Korean
font need not draw old Hangul jamo alone.

Usage: ui-chat-hangul-test.py APP STUB OUTPUT [QT_BIN]
"""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time

HERE = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("ui_chat_test", HERE / "ui-chat-test.py")
chat = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(chat)

KOREAN = {"MITCAD_LANGUAGE": "ko"}
# "Hangul" in decomposed jamo: kept as it is, not composed into syllables.
DECOMPOSED = "한글"
TYPED = ("안녕하세요! 이 설계를 한국어로 설명해 주세요: 폭 30 mm, 높이 20 mm — 「한글」 시험 " +
         DECOMPOSED + " ㅋㅋ")
# Composed through the input method, syllable by syllable.
COMPOSED = "한국어 답변"
BOXES = "상자 두 개를 넣어 주세요 (box)"
SAVE = "한글 폴더에 저장해 주세요 (save)"
FOLLOW_UP = "다시 열었습니다. 이어서 답해 주세요 — 두 번째 질문"
REPLACED = "세션이 없어도 앞의 대화를 이어서 답해 주세요"
SHORT = "코덱스와 다른 에이전트에게도 같은 한국어 질문"
# The agent's own text before the message it echoes (chat-reply.txt).
REPLY = "네, 한국어로 답합니다. 폭은 30 mm, 높이는 20 mm입니다 — 「한글」과 ㅋㅋ도 그대로 받았습니다."
FOLDER = "한글 폴더"
FILE = "대화 설계.mitcad"
API_KEY = "test-key"


def reply(text):
    return REPLY + "\n\n" + text


def first_difference(got, wanted):
    for at, (a, b) in enumerate(zip(got, wanted)):
        if a != b:
            return "at character %d: U+%04X where U+%04X was sent" % (at, ord(a), ord(b))
    return "the lengths differ: %d characters where %d were sent" % (len(got), len(wanted))


def same(got, wanted, what):
    """Byte for byte, as UTF-8."""
    if not isinstance(got, str) or got.encode("utf-8") != wanted.encode("utf-8"):
        raise RuntimeError(what + " changed on the way: " + (first_difference(got, wanted) if isinstance(got, str)
                                                               else "nothing arrived") + ": " + repr(got))


def hangul_font():
    if os.name == "nt" or sys.platform == "darwin":
        return True
    found = shutil.which("fc-list")
    if not found:
        return False
    listed = subprocess.run([found, ":lang=ko", "family"], capture_output=True, text=True, check=False)
    return bool(listed.stdout.strip())


HAS_HANGUL_FONT = hangul_font()


def old_jamo(code):
    return 0x1100 <= code <= 0x11FF or 0xA960 <= code <= 0xA97F or 0xD7B0 <= code <= 0xD7FF


def check_glyphs(rows, what):
    if not HAS_HANGUL_FONT:
        return
    for row in rows:
        missing = [code for code in row.get("missing_glyphs", [])]
        noted = [code for code in missing if old_jamo(int(code[2:], 16))]
        failed = [code for code in missing if code not in noted]
        if failed:
            raise RuntimeError(what + ": the " + row["row"] + " row shows no glyph for " + ", ".join(failed) +
                               ": " + row["text"])
        if noted:
            print("note: " + what + ": no font draws the decomposed jamo " + ", ".join(noted) + " alone")


def user_rows(rows):
    return [row for row in rows if row["row"] == "chatUser"]


def answer_rows(rows):
    return [row for row in rows if row["row"] == "chatAnswer"]


def check_message_row(rows, message, what):
    """The user's row holds the message as typed (a line of its delivery state
    or its pictures may follow)."""
    for row in user_rows(rows):
        if row["text"].encode("utf-8") == message.encode("utf-8") or \
                row["text"].startswith(message + "\n"):
            return
    raise RuntimeError(what + ": no row of the user's shows the message as typed: " + repr(message) +
                       "; rows: " + repr([row["text"] for row in user_rows(rows)]))


def check_answer_row(rows, answer, what):
    """The answer's row holds the agent's text byte for byte, and its drawn
    Markdown reads the same words."""
    for row in answer_rows(rows):
        if row["text"].encode("utf-8") == answer.encode("utf-8"):
            if row["shown"].split() != answer.split():
                raise RuntimeError(what + ": the answer reads otherwise once drawn: " + repr(row["shown"]))
            return
    texts = [row["text"] for row in answer_rows(rows)]
    near = [text for text in texts if text[:10] == answer[:10]]
    raise RuntimeError(what + ": no answer row holds the answer as sent" +
                       (" (" + first_difference(near[0], answer) + ")" if near else "") + "; rows: " + repr(texts))


def read_rows(path):
    return chat.lines(path)


def chat_ready(choice=None, agent=None, ready_wait=60):
    steps = ["wait-idle", "expect-ever '^Language: ko ' 30", "command view.chat"]
    if choice is None:
        return steps + ["wait-log 'Chat panel: ready' %d" % ready_wait]
    return steps + ["wait-log 'Chat panel: (ready|missing)' 60", "mark", "qt-choice chatAgentChoice '" + choice + "'",
                    "wait-log 'Chat: agent " + agent + "' 30", "wait-log 'Chat panel: ready' %d" % ready_wait]


def first_message(text, ended="Chat: turn ended"):
    """The first message of a fresh run: the privacy notice once."""
    return [*chat.send(text), "wait-log 'Chat panel: notice' 30", "button '.*' chatContinue",
            "wait-log '" + ended + "' 90"]


def composed_steps():
    """한국어 답변 as a Korean input method gives it: each syllable composed from
    its jamo, committed when the next jamo starts a new one, a space, and the
    last syllable committed before Enter."""
    def ime(commit, preedit):
        return "input-method '" + commit + "' '" + preedit + "'"
    return [
        "mark", "focus-widget chatInput",
        ime("", "ㅎ"), ime("", "하"), ime("", "한"),
        # The syllable being composed is not the field's text yet.
        "expect-widget-property chatInput plainText ''",
        ime("한", "ㄱ"), ime("", "구"), ime("", "국"),
        "expect-widget-property chatInput plainText '한'",
        ime("국", "ㅇ"), ime("", "어"), ime("어", ""),
        "type ' '",
        ime("", "ㄷ"), ime("", "다"), ime("", "답"), ime("답", "ㅂ"), ime("", "벼"), ime("", "변"),
        ime("변", ""),
        "expect-widget-property chatInput plainText '" + COMPOSED + "'",
        "key Return",
        "wait-log 'Chat: turn ended \\(success\\)' 60",
    ]


def history_texts(work, role):
    return [entry.get("text", "") for path in (work / "mitcad_chat_dir").glob("*.jsonl")
            for entry in chat.lines(path) if entry.get("role") == role]


def claude_runs(app, stub, out):
    with tempfile.TemporaryDirectory(prefix="chat-hangul-", dir=out) as temporary:
        work = Path(temporary)
        designs = work / "designs"
        (designs / FOLDER).mkdir(parents=True)
        chat.install_stub(stub, work / "clients")
        (work / "claude-signed-in").write_text("", encoding="utf-8")
        (work / "chat-reply.txt").write_bytes(REPLY.encode("utf-8"))
        saved = designs / FOLDER / FILE
        env = dict(KOREAN, MITCAD_TEST_CHAT_SAVE_PATH=str(saved))
        rows_path = work / "rows-claude.jsonl"
        script = [
            *chat_ready(),
            *first_message(TYPED, "Chat: turn ended \\(success\\)"),
            *composed_steps(),
            *chat.send(BOXES),
            "wait-log 'Chat: the message.s 2 step\\(s\\) merged into .AI: " + BOXES.replace("(", "\\(").replace(")", "\\)") +
            ".' 120",
            "expect-model-bodies 2 7000",
            *chat.send(SAVE),
            "wait-log 'Chat: approval asked for document_save ' 60",
            "wait-log 'Chat panel: approval card' 30",
            "button '.*' chatAllowOnce",
            "wait-log 'MCP: an agent saved' 60",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            "wait-log 'Chat: the conversation follows the design to ' 30",
            "expect-file '" + str(saved) + "'",
            "chat-rows '" + str(rows_path) + "'",
            "screenshot '" + str(out / "chat-hangul.png") + "'",
        ]
        chat.run(app, "hangul", work, out, "floating", script, extra_env=env)
        messages = [m for m in chat.lines(work / "chat-messages.jsonl") if not m.get("agent")]
        sent = [TYPED, COMPOSED, BOXES, SAVE]
        if len(messages) != len(sent):
            raise RuntimeError("the agent got %d messages, not %d: %r" % (len(messages), len(sent),
                                                                          [m["text"] for m in messages]))
        for message, wanted in zip(messages, sent):
            same(message["text"], wanted, "the message the agent got")
        rows = read_rows(rows_path)
        for wanted in sent:
            check_message_row(rows, wanted, "the panel")
        check_answer_row(rows, reply(TYPED), "the panel")
        check_answer_row(rows, reply(COMPOSED), "the panel")
        cards = [row for row in rows if row["row"] == "chatApprovalText"]
        if not cards or FILE not in cards[-1]["shown"] or FOLDER not in cards[-1]["shown"]:
            raise RuntimeError("the approval card does not name the Hangul folder and file: " +
                               repr([row["shown"] for row in cards]))
        check_glyphs(rows, "the panel")
        stored = history_texts(work, "user")
        for wanted in sent:
            if wanted not in stored:
                raise RuntimeError("the stored history lacks the message as typed: " + repr(wanted))
        answers = history_texts(work, "assistant")
        for wanted in (reply(TYPED), reply(COMPOSED)):
            if wanted not in answers:
                raise RuntimeError("the stored history lacks the answer as sent: " + repr(wanted))

        # The design opened again by its Hangul path: the same rows, and the
        # resumed session gets a Korean follow-up exactly.
        reopened_path = work / "rows-reopened.jsonl"
        after_path = work / "rows-reopened-after.jsonl"
        reopen = [
            "wait-idle",
            "expect-ever 'Chat: history of [1-9][0-9]* entries shown' 60",
            *chat_ready(),
            "chat-rows '" + str(reopened_path) + "'",
            *chat.send(FOLLOW_UP),
            "wait-log 'Chat: Claude Code started \\(resuming session ' 30",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            "chat-rows '" + str(after_path) + "'",
        ]
        chat.run(app, "hangul-reopen", work, out, "floating", reopen, extra_args=(str(saved),), extra_env=env)
        reopened = read_rows(reopened_path)
        for wanted in sent:
            check_message_row(reopened, wanted, "the reopened design's panel")
        check_answer_row(reopened, reply(TYPED), "the reopened design's panel")
        check_answer_row(reopened, reply(COMPOSED), "the reopened design's panel")
        check_glyphs(reopened, "the reopened design's panel")
        same(chat.lines(work / "chat-messages.jsonl")[-1]["text"], FOLLOW_UP, "the follow-up the resumed session got")
        after = read_rows(after_path)
        check_message_row(after, FOLLOW_UP, "the reopened design's panel")
        check_answer_row(after, reply(FOLLOW_UP), "the reopened design's panel")

        # The agent's own session gone: the new session gets the earlier
        # conversation in Korean, exactly.
        (work / "sessions-gone").write_text("", encoding="utf-8")
        replaced_path = work / "rows-replaced.jsonl"
        replaced = [
            *chat_ready(),
            *chat.send(REPLACED),
            "wait-log 'Chat: earlier conversation for a replacement session: [1-9][0-9]* entries' 30",
            "wait-log 'Chat: turn ended \\(success\\)' 60",
            "chat-rows '" + str(replaced_path) + "'",
        ]
        chat.run(app, "hangul-replaced", work, out, "floating", replaced, extra_args=(str(saved),), extra_env=env)
        last = chat.lines(work / "chat-messages.jsonl")[-1]
        same(last["text"], REPLACED, "the message the new session got")
        handoff = last.get("handoff", "")
        for wanted in ("[user] " + TYPED, "[user] " + COMPOSED, "[assistant] " + reply(TYPED),
                       "[user] " + FOLLOW_UP, "[assistant] " + reply(FOLLOW_UP)):
            if wanted not in handoff:
                raise RuntimeError("the new session's earlier conversation lacks " + repr(wanted) + ": " + handoff)
        check_answer_row(read_rows(replaced_path), reply(REPLACED), "the replaced session's panel")


def codex_run(app, stub, out):
    with tempfile.TemporaryDirectory(prefix="chat-hangul-codex-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        chat.install_stub(stub, work / "clients")
        chat.install_stub(stub, work / "clients", "codex")
        (work / "claude-signed-in").write_text("", encoding="utf-8")
        (work / "codex-signed-in").write_text("", encoding="utf-8")
        (work / "chat-reply.txt").write_bytes(REPLY.encode("utf-8"))
        rows_path = work / "rows-codex.jsonl"
        script = [
            *chat_ready("Codex", "Codex"),
            *first_message(SHORT),
            "chat-rows '" + str(rows_path) + "'",
        ]
        chat.run(app, "hangul-codex", work, out, "floating", script, extra_env=KOREAN)
        got = [m for m in chat.lines(work / "chat-messages.jsonl") if m.get("agent") == "codex"]
        if len(got) != 1:
            raise RuntimeError("Codex got %d messages, not 1" % len(got))
        same(got[0]["text"], SHORT, "the message Codex got")
        rows = read_rows(rows_path)
        check_message_row(rows, SHORT, "Codex's panel")
        check_answer_row(rows, reply(SHORT), "Codex's panel")
        check_glyphs(rows, "Codex's panel")


def acp_run(app, stub, out):
    with tempfile.TemporaryDirectory(prefix="chat-hangul-acp-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        chat.install_stub(stub, work / "clients", "acp-test-agent")
        (work / "chat-reply.txt").write_bytes(REPLY.encode("utf-8"))
        rows_path = work / "rows-acp.jsonl"
        # The custom command's name in the Korean interface
        # (app/translations/mitcad_ko.ts, "Custom command").
        custom = "사용자 지정 명령"
        script = [
            "wait-idle",
            "set-setting chat/acp/enabled true",
            "set-setting chat/acp/arguments --acp-test",
            "set-setting chat/acp/command acp-test-agent",
            *chat_ready(custom, custom),
            *first_message(SHORT),
            "chat-rows '" + str(rows_path) + "'",
        ]
        chat.run(app, "hangul-acp", work, out, "floating", script, extra_env=KOREAN)
        got = [m for m in chat.lines(work / "chat-messages.jsonl") if m.get("agent") == "acp"]
        if len(got) != 1:
            raise RuntimeError("the custom command got %d messages, not 1" % len(got))
        same(got[0]["text"], SHORT, "the message the custom command got")
        rows = read_rows(rows_path)
        check_message_row(rows, SHORT, "the custom command's panel")
        check_answer_row(rows, reply(SHORT), "the custom command's panel")
        check_glyphs(rows, "the custom command's panel")


class Service(BaseHTTPRequestHandler):
    """A scripted model service (no AI) that answers in Korean: the Anthropic
    Messages API under /v1/messages and an OpenAI-compatible endpoint under
    /v1/chat/completions, both streamed in raw UTF-8 (not as \\u escapes),
    each event written in two parts split inside a Hangul character's bytes.
    The answer is REPLY, an empty line and the message's text."""

    log_path = None
    lock = threading.Lock()

    def log_message(self, *args):
        pass

    def record(self, entry):
        with self.lock, open(self.log_path, "a", encoding="utf-8") as log:
            log.write(json.dumps(entry, ensure_ascii=False) + "\n")

    def reply_json(self, status, value):
        data = json.dumps(value, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def put(self, text):
        data = text.encode("utf-8")
        split = next((at + 1 for at, byte in enumerate(data) if byte >= 0xC0), 0)
        if split:
            self.wfile.write(data[:split])
            self.wfile.flush()
            time.sleep(0.02)
        self.wfile.write(data[split:])
        self.wfile.flush()

    def do_GET(self):
        if self.path.startswith("/v1/models?"):
            return self.reply_json(200, {"data": [{"id": "claude-test", "display_name": "Claude Test"}],
                                         "has_more": False})
        if self.path == "/v1/models":
            return self.reply_json(200, {"object": "list", "data": [{"id": "hangul-test", "object": "model"}]})
        return self.reply_json(404, {"error": {"message": "not found"}})

    @staticmethod
    def texts(content):
        if isinstance(content, str):
            return [content]
        return [part.get("text", "") for part in content or [] if part.get("type") == "text"]

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length", "0")))
        body = json.loads(raw.decode("utf-8") or "{}")
        messages = body.get("messages", [])
        users = [m for m in messages if m.get("role") == "user" and self.texts(m.get("content"))]
        said = self.texts(users[-1]["content"]) if users else []
        text = said[0] if said else ""
        api = "anthropic" if self.path == "/v1/messages" else "openai" if self.path == "/v1/chat/completions" else ""
        if not api:
            return self.reply_json(404, {"error": {"message": "not found"}})
        self.record({"api": api, "text": text, "key": self.headers.get("x-api-key")})
        answer = reply(text)
        pieces = [answer[at:at + 3] for at in range(0, len(answer), 3)]
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        if api == "anthropic":
            def event(name, data):
                self.put("event: %s\ndata: %s\n\n" % (name, json.dumps(data, ensure_ascii=False)))
            event("message_start", {"type": "message_start", "message": {"id": "msg_hangul", "content": []}})
            event("content_block_start", {"type": "content_block_start", "index": 0,
                                          "content_block": {"type": "text", "text": ""}})
            for piece in pieces:
                event("content_block_delta", {"type": "content_block_delta", "index": 0,
                                              "delta": {"type": "text_delta", "text": piece}})
            event("content_block_stop", {"type": "content_block_stop", "index": 0})
            event("message_delta", {"type": "message_delta", "delta": {"stop_reason": "end_turn"}})
            event("message_stop", {"type": "message_stop"})
            return None
        for at, piece in enumerate(pieces):
            delta = {"role": "assistant", "content": piece} if at == 0 else {"content": piece}
            finish = "stop" if at == len(pieces) - 1 else None
            self.put("data: %s\n\n" % json.dumps({"choices": [{"index": 0, "delta": delta, "finish_reason": finish}]},
                                                 ensure_ascii=False))
        self.put("data: [DONE]\n\n")
        return None


def serve(log_path):
    handler = type("Scripted", (Service,), {"log_path": log_path})
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def api_runs(app, out):
    for label, preset, url, choice in (
            ("api", "anthropic", "http://127.0.0.1:%d", "Anthropic API"),
            ("local", "ollama", "http://localhost:%d/v1", "Ollama")):
        with tempfile.TemporaryDirectory(prefix="chat-hangul-" + label + "-", dir=out) as temporary:
            work = Path(temporary)
            (work / "designs").mkdir()
            (work / "clients").mkdir()
            requests = work / "api-requests.jsonl"
            server = serve(requests)
            rows_path = work / ("rows-" + label + ".jsonl")
            try:
                script = [
                    "wait-idle",
                    "set-setting chat/api/" + preset + "/enabled true",
                    "set-setting chat/api/" + preset + "/url " + url % server.server_address[1],
                    *chat_ready(choice, choice),
                    *first_message(SHORT, "Chat: turn ended \\(success\\)"),
                    "chat-rows '" + str(rows_path) + "'",
                ]
                chat.run(app, "hangul-" + label, work, out, "floating", script,
                         extra_env=dict(KOREAN, ANTHROPIC_API_KEY=API_KEY))
            finally:
                server.shutdown()
            got = [entry for entry in chat.lines(requests) if entry.get("text")]
            if not got:
                raise RuntimeError(choice + ": the service got no message")
            same(got[-1]["text"], SHORT, choice + ": the message the service got")
            rows = read_rows(rows_path)
            check_message_row(rows, SHORT, choice + "'s panel")
            check_answer_row(rows, reply(SHORT), choice + "'s panel")
            check_glyphs(rows, choice + "'s panel")


def main():
    app, stub, output = sys.argv[1:4]
    if len(sys.argv) > 4:
        os.environ["PATH"] = sys.argv[4] + os.pathsep + os.environ.get("PATH", "")
    out = Path(output).resolve()
    out.mkdir(parents=True, exist_ok=True)
    if not HAS_HANGUL_FONT:
        print("note: no font with Hangul (fonts-noto-cjk); the glyph check is left out")
    claude_runs(app, stub, out)
    codex_run(app, stub, out)
    acp_run(app, stub, out)
    api_runs(app, out)
    print("PASS: chat panel in Korean: Korean messages typed and composed through the input method reach Claude "
          "Code, Codex, a custom command, the Anthropic API and a local model byte for byte, and their streamed "
          "Hangul answers show byte for byte" + (" with a glyph for every character" if HAS_HANGUL_FONT else "") +
          "; the undo step, the Hangul save path, the reopened history and a replaced session's handoff keep them")


if __name__ == "__main__":
    main()
