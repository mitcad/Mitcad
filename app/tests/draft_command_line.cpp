// SPDX-License-Identifier: MIT
// The 2D drafting command line (mitcad#4735): what it sends for typed
// text, Enter, Space, Esc, Backspace, option links, clicks and
// selections, and how it shows a response's prompt, options, default (in
// <…> and grey) and refusal. The
// backend is a stand-in that records the inputs and answers as the core's
// command line does (core/drafting/src/command, tested there).
#include "UnitTests.hpp"
#include "drawings/DraftCommandLine.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>

#include <cstdio>

namespace {

QJsonObject probePrompt(const QString& prompt, const QString& defaultText, bool withOptions) {
  QJsonObject view{{QStringLiteral("ask"), QStringLiteral("point")}, {QStringLiteral("prompt"), prompt}};
  if (!defaultText.isEmpty()) {
    view.insert(QStringLiteral("default"), defaultText);
  }
  if (withOptions) {
    view.insert(QStringLiteral("options"),
                QJsonArray{QJsonObject{{QStringLiteral("id"), QStringLiteral("close")},
                                       {QStringLiteral("name"), QStringLiteral("Close")}},
                           QJsonObject{{QStringLiteral("id"), QStringLiteral("undo_all")},
                                       {QStringLiteral("name"), QStringLiteral("A<B")}}});
  }
  return QJsonObject{{QStringLiteral("command"), QStringLiteral("test_polyline")}, {QStringLiteral("prompt"), view}};
}

void press(QWidget* widget, Qt::Key key, const QString& text = QString()) {
  QKeyEvent event(QEvent::KeyPress, key, Qt::NoModifier, text);
  QCoreApplication::sendEvent(widget, &event);
}

} // namespace

int draftCommandLineTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_command_line: %s\n", message);
      ++failures;
    }
  };

  QList<QJsonObject> sent;
  QJsonObject answer;
  DraftCommandLine line;
  line.setBackend([&](const QJsonObject& input) {
    sent.append(input);
    return answer;
  });
  line.setCommandNames({QStringLiteral("Test Polyline"), QStringLiteral("Probe")});
  int responses = 0;
  QObject::connect(&line, &DraftCommandLine::responded, &line, [&](const QJsonObject&) { ++responses; });

  // Idle: no prompt, names complete.
  check(line.promptLabel()->isHidden() && line.runningCommand().isEmpty(), "idle: no prompt");

  // A command typed and Enter.
  answer = probePrompt(QStringLiteral("First point"), QString(), false);
  line.field()->setText(QStringLiteral("test polyline"));
  emit line.field()->returnPressed();
  check(sent.size() == 1 && sent.last().value(QStringLiteral("input")).toString() == QStringLiteral("text") &&
            sent.last().value(QStringLiteral("text")).toString() == QStringLiteral("test polyline"),
        "Enter sends the typed text");
  check(!sent.last().contains(QStringLiteral("cursor")), "no pointer, no cursor");
  check(line.field()->text().isEmpty(), "the field is emptied");
  check(line.runningCommand() == QStringLiteral("test_polyline") && line.promptText() == QStringLiteral("First point") &&
            !line.promptLabel()->isHidden(),
        "the prompt is shown");
  check(responses == 1, "each response is signalled");

  // Coordinates with the pointer for a direct distance.
  answer = probePrompt(QStringLiteral("Next point"), QStringLiteral("10,5"), true);
  line.setPointer(QPointF(3.0, 4.0));
  line.field()->setText(QStringLiteral("@10<45"));
  emit line.field()->returnPressed();
  const QJsonArray cursor = sent.last().value(QStringLiteral("cursor")).toArray();
  check(cursor.size() == 2 && cursor[0].toDouble() == 3.0 && cursor[1].toDouble() == 4.0, "the pointer goes along");
  check(line.field()->placeholderText() == QStringLiteral("10,5"), "the default is shown in the empty field");
  check(line.defaultText() == QStringLiteral("10,5") &&
            line.promptLabel()->text().startsWith(QStringLiteral("Next point &lt;10,5&gt;")),
        "the default is shown in <...> after the prompt");
  check(line.optionIds() == QStringList({QStringLiteral("close"), QStringLiteral("undo_all")}), "the options are kept");
  const QString rich = line.promptLabel()->text();
  check(rich.contains(QStringLiteral("href=\"option:close\"")) && rich.contains(QStringLiteral("A&lt;B")),
        "the options are links, their names escaped");

  // An option link clicked.
  emit line.promptLabel()->linkActivated(QStringLiteral("option:close"));
  check(sent.last().value(QStringLiteral("input")).toString() == QStringLiteral("option") &&
            sent.last().value(QStringLiteral("id")).toString() == QStringLiteral("close"),
        "a link sends its option");

  // Backspace: with text it edits, in an empty field it takes back.
  const qsizetype before = sent.size();
  line.field()->setText(QStringLiteral("12"));
  press(line.field(), Qt::Key_Backspace);
  check(sent.size() == before, "Backspace with text sends nothing");
  line.field()->clear();
  press(line.field(), Qt::Key_Backspace);
  check(sent.size() == before + 1 && sent.last().value(QStringLiteral("input")).toString() == QStringLiteral("back"),
        "Backspace in an empty field takes back the last value");

  // Space is Enter at a point prompt: it sends what is typed.
  line.field()->setText(QStringLiteral("@1,0"));
  press(line.field(), Qt::Key_Space, QStringLiteral(" "));
  check(sent.last().value(QStringLiteral("input")).toString() == QStringLiteral("text") &&
            sent.last().value(QStringLiteral("text")).toString() == QStringLiteral("@1,0") &&
            line.field()->text().isEmpty(),
        "Space sends the typed text where no text is asked");

  // Where a text is asked, Space is a space.
  QJsonObject textPrompt = probePrompt(QStringLiteral("Text"), QString(), false);
  QJsonObject textView = textPrompt.value(QStringLiteral("prompt")).toObject();
  textView.insert(QStringLiteral("ask"), QStringLiteral("text"));
  textPrompt.insert(QStringLiteral("prompt"), textView);
  line.showResponse(textPrompt);
  check(line.ask() == QStringLiteral("text") && line.defaultText().isEmpty(), "a text prompt");
  const qsizetype typing = sent.size();
  line.field()->setText(QStringLiteral("Detail"));
  line.field()->setCursorPosition(6);
  press(line.field(), Qt::Key_Space, QStringLiteral(" "));
  check(sent.size() == typing && line.field()->text() == QStringLiteral("Detail "),
        "Space types a space in a text");
  line.field()->clear();
  answer = probePrompt(QStringLiteral("Next point"), QStringLiteral("10,5"), true);
  line.showResponse(answer);

  // A refusal is shown and the prompt stays.
  answer = probePrompt(QStringLiteral("Next point"), QString(), true);
  answer.insert(QStringLiteral("message"), QStringLiteral("x is no point."));
  line.field()->setText(QStringLiteral("x"));
  emit line.field()->returnPressed();
  check(line.message() == QStringLiteral("x is no point.") && line.promptText() == QStringLiteral("Next point"),
        "a refusal is shown under the prompt");
  check(line.field()->placeholderText().isEmpty(), "no default, no grey text");

  // Clicks and selections from the drawing area.
  line.givePoint(QPointF(1.5, -2.0));
  const QJsonArray at = sent.last().value(QStringLiteral("at")).toArray();
  check(sent.last().value(QStringLiteral("input")).toString() == QStringLiteral("point") && at.size() == 2 &&
            at[0].toDouble() == 1.5 && at[1].toDouble() == -2.0,
        "a click sends its point");
  line.giveSelection({QStringLiteral("2A"), QStringLiteral("2B")});
  check(sent.last().value(QStringLiteral("handles")).toArray().size() == 2, "a selection sends its handles");

  // Esc ends the command (what it did stays, in the core); the line is
  // idle again.
  answer = QJsonObject{{QStringLiteral("ended"), QStringLiteral("cancelled")}};
  line.field()->setText(QStringLiteral("5"));
  press(line.field(), Qt::Key_Escape);
  check(sent.last().value(QStringLiteral("input")).toString() == QStringLiteral("cancel"), "Esc sends Cancel");
  check(line.field()->text().isEmpty() && line.runningCommand().isEmpty() && line.promptLabel()->isHidden() &&
            line.message().isEmpty(),
        "after Cancel the line is idle and empty");
  // Idle Backspace sends nothing.
  const qsizetype idle = sent.size();
  press(line.field(), Qt::Key_Backspace);
  check(sent.size() == idle, "Backspace with no command sends nothing");
  // Space (or Enter) in the empty field with no command: an empty text,
  // which the core takes as the last command again.
  answer = probePrompt(QStringLiteral("First point"), QString(), false);
  press(line.field(), Qt::Key_Space, QStringLiteral(" "));
  check(sent.size() == idle + 1 && sent.last().value(QStringLiteral("text")).toString().isEmpty() &&
            line.runningCommand() == QStringLiteral("test_polyline"),
        "Space at an empty prompt repeats the last command");

  // The input history (mitcad#5228): what was typed, newest first with
  // Up, back with Down to what was being typed; an empty Enter is none.
  check(line.typedInputs() == QStringList({QStringLiteral("test polyline"), QStringLiteral("@10<45"),
                                           QStringLiteral("@1,0"), QStringLiteral("x")}),
        "the typed texts are kept, oldest first");
  line.field()->setText(QStringLiteral("half"));
  press(line.field(), Qt::Key_Up);
  check(line.field()->text() == QStringLiteral("x"), "Up recalls the newest input");
  press(line.field(), Qt::Key_Up);
  check(line.field()->text() == QStringLiteral("@1,0"), "Up again the one before");
  press(line.field(), Qt::Key_Up);
  press(line.field(), Qt::Key_Up);
  press(line.field(), Qt::Key_Up);
  check(line.field()->text() == QStringLiteral("test polyline"), "Up stops at the oldest");
  press(line.field(), Qt::Key_Down);
  check(line.field()->text() == QStringLiteral("@10<45"), "Down the next newer one");
  press(line.field(), Qt::Key_Down);
  press(line.field(), Qt::Key_Down);
  press(line.field(), Qt::Key_Down);
  check(line.field()->text() == QStringLiteral("half"), "Down past the newest: what was being typed");
  press(line.field(), Qt::Key_Down);
  check(line.field()->text() == QStringLiteral("half"), "Down without a recalled input does nothing");
  // A recalled input sent as typed; it is the newest again only once.
  press(line.field(), Qt::Key_Up);
  press(line.field(), Qt::Key_Up);
  const qsizetype recalling = sent.size();
  emit line.field()->returnPressed();
  check(sent.size() == recalling + 1 && sent.last().value(QStringLiteral("text")).toString() == QStringLiteral("@1,0"),
        "a recalled input is sent with Enter");
  check(line.typedInputs().size() == 5 && line.typedInputs().constLast() == QStringLiteral("@1,0"),
        "the recalled input is the newest now");
  line.field()->setText(QStringLiteral("@1,0"));
  emit line.field()->returnPressed();
  check(line.typedInputs().size() == 5, "the same input again at once is kept once");

  // The command history's lines each response gives (mitcad#5228).
  int undone = 0;
  int redone = 0;
  QObject::connect(&line, &DraftCommandLine::undoAsked, &line, [&](int steps) { undone += steps; });
  QObject::connect(&line, &DraftCommandLine::redoAsked, &line, [&] { ++redone; });
  const qsizetype lines = line.historyLines().size();
  answer = QJsonObject{{QStringLiteral("ended"), QStringLiteral("finished")},
                       {QStringLiteral("history"), QJsonArray{QStringLiteral("Command: u")}},
                       {QStringLiteral("undo_request"),
                        QJsonObject{{QStringLiteral("action"), QStringLiteral("undo")}, {QStringLiteral("steps"), 1}}}};
  line.field()->setText(QStringLiteral("u"));
  emit line.field()->returnPressed();
  check(line.historyLines().size() == lines + 1 && line.historyLines().constLast() == QStringLiteral("Command: u"),
        "a response's history lines are kept");
  // U typed: the undo stack is asked for one step; Undo with a number for
  // that many; Redo for its step.
  check(undone == 1 && redone == 0, "U asks for one undo step");
  answer.insert(QStringLiteral("undo_request"),
                QJsonObject{{QStringLiteral("action"), QStringLiteral("undo")}, {QStringLiteral("steps"), 3}});
  line.field()->setText(QStringLiteral("3"));
  emit line.field()->returnPressed();
  check(undone == 4, "Undo 3 asks for three undo steps");
  answer.insert(QStringLiteral("undo_request"), QJsonObject{{QStringLiteral("action"), QStringLiteral("redo")}});
  line.field()->setText(QStringLiteral("redo"));
  emit line.field()->returnPressed();
  check(undone == 4 && redone == 1, "Redo asks for the redo step");
  answer.remove(QStringLiteral("undo_request"));
  line.field()->setText(QStringLiteral("line"));
  emit line.field()->returnPressed();
  check(undone == 4 && redone == 1, "a response without a request asks nothing");
  // The last thousand lines are kept.
  QJsonArray many;
  for (int i = 0; i < DraftCommandLine::kHistoryLines + 5; ++i) {
    many.append(QStringLiteral("line %1").arg(i));
  }
  line.showResponse(QJsonObject{{QStringLiteral("history"), many}});
  check(line.historyLines().size() == DraftCommandLine::kHistoryLines &&
            line.historyLines().constFirst() == QStringLiteral("line 5"),
        "the history keeps its last thousand lines");
  return failures;
}
MITCAD_UNIT_TEST(draftCommandLineTests);
