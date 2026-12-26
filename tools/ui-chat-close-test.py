# SPDX-License-Identifier: MIT
# check-all sources: app/agent app/tests/chat_test_agent.cpp tools/ui-chat-test.py tools/ui-chat-close-test.py
"""A window closed with an idle chat leaves the chat's program its time to
end by itself (mitcad#6469; mitcad#5208 for Codex, tools/ui-chat-test.py's
run "full"). The real UI with the scripted test agent
(app/tests/chat_test_agent.cpp), which with the work folder's chat-ends-slowly
takes 700 ms for its own ending once its input is closed and then records
it (chat-ends.jsonl), as a real agent writes its session file: a program
killed with its window records nothing.

Two runs:

  close-tab   Claude Code: a message answered in a design's tab, another
              design beside it, the first tab closed while MitCad runs on:
              the program ends itself.
  close-quit  a custom command over the Agent Client Protocol: a message
              answered, then MitCad quits with the idle chat.

Usage: ui-chat-close-test.py <app> <test_chat_agent> <output folder> [Qt's program folder]
"""
import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("ui_chat_test", HERE / "ui-chat-test.py")
chat = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(chat)


def ended(work, text, agent, name):
    """The program ended by itself, once, and no process was deleted while
    it ran."""
    destroyed = [line for line in text.splitlines() if "QProcess: Destroyed while process" in line]
    if destroyed:
        raise RuntimeError(name + ": a process was deleted while it ran: " + repr(destroyed))
    record = work / "chat-ends.jsonl"
    ends = [end["agent"] for end in chat.lines(record)] if record.exists() else []
    if ends != [agent]:
        raise RuntimeError(name + ": the agent's program did not end by itself: " + repr(ends))


def first_message(text, turn_end):
    return [
        *chat.send(text),
        "wait-log 'Chat panel: notice' 30",
        "button '^Continue$' chatContinue",
        "wait-log 'Chat: turn ended \\(" + turn_end + "\\)' 60",
    ]


def close_tab(app, stub, out):
    with tempfile.TemporaryDirectory(prefix="chat-close-tab-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        chat.install_stub(stub, work / "clients")
        (work / "claude-signed-in").write_text("", encoding="utf-8")
        (work / "chat-ends-slowly").write_text("", encoding="utf-8")
        # A design of its own: an untitled one nothing is made in would
        # give its window to the next design.
        design = work / "designs" / "part.mitcad"
        subprocess.run([str(chat.bridge_program(app)), "run", str(HERE / "ui-scripts" / "panel-message-top.json"),
                        "--save", str(design)], check=True)
        script = [
            "wait-idle",
            "expect-document-windows 1",
            "command view.chat",
            "wait-log 'Chat panel: ready' 60",
            *first_message("hello from the first design", "success"),
            "mark",
            "command file.new_design",
            "wait-log '^Document window created: ' 30",
            "wait-idle",
            "expect-document-windows 2",
            "mark",
            "document-tab-close 0",
            "wait-log '^Document tab closed: ' 10",
            "wait-log 'Chat: Claude Code.s conversation closed' 10",
            "expect-document-windows 1",
            # MitCad runs on: the closed window's program ends itself.
            "expect-file '" + str(work / "chat-ends.jsonl") + "' 10",
        ]
        text = chat.run(app, "close-tab", work, out, "floating", script, extra_args=(str(design),))
        ended(work, text, "claude", "close-tab")


def close_quit(app, stub, out):
    with tempfile.TemporaryDirectory(prefix="chat-close-quit-", dir=out) as temporary:
        work = Path(temporary)
        (work / "designs").mkdir()
        chat.install_stub(stub, work / "clients")
        chat.install_stub(stub, work / "clients", "acp-test-agent")
        (work / "claude-signed-in").write_text("", encoding="utf-8")
        script = [
            "wait-idle",
            "set-setting chat/acp/enabled true",
            "set-setting chat/acp/arguments --acp-test",
            "set-setting chat/acp/command acp-test-agent",
            "command view.chat",
            "wait-log 'Chat panel: (ready|missing)' 60",
            "mark",
            "qt-choice chatAgentChoice 'Custom command'",
            "wait-log 'Chat: agent Custom command' 30",
            "wait-log 'Chat panel: ready' 60",
            *first_message("hello from the last design", "end_turn"),
        ]
        # Only the conversation's program records its end: the handshake
        # check's is ended by MitCad as soon as it has answered.
        (work / "chat-ends-slowly").write_text("", encoding="utf-8")
        text = chat.run(app, "close-quit", work, out, "floating", script)
        if "Chat: the custom command's conversation closed" not in text:
            raise RuntimeError("close-quit: the chat was not ended as MitCad quit")
        ended(work, text, "acp", "close-quit")


def main():
    app, stub, output = sys.argv[1:4]
    if len(sys.argv) > 4:
        os.environ["PATH"] = sys.argv[4] + os.pathsep + os.environ.get("PATH", "")
    out = Path(output).resolve()
    out.mkdir(parents=True, exist_ok=True)
    chat.PACING.update(chat.FAST_PACING)
    close_tab(app, stub, out)
    close_quit(app, stub, out)
    print("PASS: Claude Code and a custom command end by themselves when their chat's window closes")


if __name__ == "__main__":
    main()
