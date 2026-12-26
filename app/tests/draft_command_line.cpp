// SPDX-License-Identifier: MIT
// The 2D drafting command line (mitcad#4735): what it sends for typed
// text, Enter, Space, Esc, Backspace, option links, clicks and
// selections, and how it shows a response's prompt, options, default (in
// <…> and grey) and refusal. The
// backend is a stand-in that records the inputs and answers as the core's
// command line does (core/drafting/src/command, tested there). The command
// history shown over the drawing area (mitcad#5239, DraftCommandHistory):
// F2, its button, Esc, its text copied, characters typed in it. Delete and
// the Undo and Redo keys (mitcad#6791): the selection's and the window's
// with nothing typed, the text's with text in the field.
#include "UnitTests.hpp"
#include "drawings/DraftCommandHistory.hpp"
#include "drawings/DraftCommandLine.hpp"

#include <QClipboard>
#include <QCoreApplication>
#include <QGuiApplication>
#include <QHideEvent>
#include <QJsonArray>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QToolButton>
#include <QWidget>

#include <cstdio>
#include <functional>
#include <utility>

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

void press(QWidget* widget, Qt::Key key, const QString& text = QString(),
           Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  QKeyEvent event(QEvent::KeyPress, key, modifiers, text);
  QCoreApplication::sendEvent(widget, &event);
}

// Whether a widget takes a key's shortcut offer, so that no shortcut of the
// window's runs with it.
bool takesOffer(QWidget* widget, Qt::Key key, const QString& text = QString(),
                Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  QKeyEvent event(QEvent::ShortcutOverride, key, modifiers, text);
  event.ignore();
  QCoreApplication::sendEvent(widget, &event);
  return event.isAccepted();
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

  // Delete and Backspace in the empty field with no command running ask for
  // the selection to be erased (mitcad#6791), the keypad's Delete too.
  int erased = 0;
  QObject::connect(&line, &DraftCommandLine::eraseAsked, &line, [&erased] { ++erased; });
  press(line.field(), Qt::Key_Delete);
  press(line.field(), Qt::Key_Delete, QString(), Qt::KeypadModifier);
  press(line.field(), Qt::Key_Backspace, QStringLiteral("\b"));
  check(erased == 3 && sent.size() == idle, "Delete and Backspace in the idle, empty field do not ask for Erase");
  press(line.field(), Qt::Key_Delete, QString(), Qt::ShiftModifier);
  check(erased == 3, "Shift+Delete asks for Erase");
  // With text they edit it.
  line.field()->setText(QStringLiteral("line"));
  line.field()->setCursorPosition(0);
  press(line.field(), Qt::Key_Delete);
  check(line.field()->text() == QStringLiteral("ine"), "Delete does not edit the typed text");
  line.field()->setCursorPosition(3);
  press(line.field(), Qt::Key_Backspace, QStringLiteral("\b"));
  check(line.field()->text() == QStringLiteral("in") && erased == 3 && !line.askErase(),
        "Backspace does not edit the typed text, or Erase is asked for");
  // While a command runs Delete does nothing and Backspace takes back.
  line.field()->clear();
  line.showResponse(probePrompt(QStringLiteral("First point"), QString(), false));
  press(line.field(), Qt::Key_Delete);
  check(erased == 3 && sent.size() == idle && !line.askErase(), "Delete does something while a command runs");
  press(line.field(), Qt::Key_Backspace, QStringLiteral("\b"));
  check(erased == 3 && sent.size() == idle + 1 &&
            sent.last().value(QStringLiteral("input")).toString() == QStringLiteral("back"),
        "Backspace while a command runs does not take back the last value");
  line.showResponse(QJsonObject{{QStringLiteral("ended"), QStringLiteral("cancelled")}});
  sent.removeLast();

  // Undo and Redo by their keys (mitcad#6791): with nothing typed the field
  // leaves their shortcut offer to the window's, and does not bring back a
  // text it held; with text they edit it. The user's own keys too.
  line.setHistoryKeys([](bool undo) {
    return undo ? QList<QKeySequence>{QKeySequence(Qt::CTRL | Qt::Key_Z), QKeySequence(Qt::ALT | Qt::Key_F7)}
                : QList<QKeySequence>{QKeySequence(Qt::CTRL | Qt::Key_Y), QKeySequence(Qt::Key_L)};
  });
  line.field()->clear();
  line.field()->insert(QStringLiteral("circle"));
  line.field()->clear(); // as a command sent empties it
  check(!takesOffer(line.field(), Qt::Key_Z, QString(), Qt::ControlModifier) &&
            !takesOffer(line.field(), Qt::Key_Y, QString(), Qt::ControlModifier) &&
            !takesOffer(line.field(), Qt::Key_F7, QString(), Qt::AltModifier),
        "the empty field takes Undo's or Redo's key from the window");
  press(line.field(), Qt::Key_Z, QString(), Qt::ControlModifier);
  check(line.field()->text().isEmpty(), "Ctrl+Z in the empty field brings back the text it held");
  line.field()->insert(QStringLiteral("arc"));
  check(takesOffer(line.field(), Qt::Key_Z, QString(), Qt::ControlModifier) &&
            takesOffer(line.field(), Qt::Key_Y, QString(), Qt::ControlModifier) &&
            takesOffer(line.field(), Qt::Key_F7, QString(), Qt::AltModifier),
        "with text in the field Undo's or Redo's key is not the text's");
  press(line.field(), Qt::Key_Backspace, QStringLiteral("\b"));
  check(line.field()->text() == QStringLiteral("ar"), "Backspace does not edit the text before Ctrl+Z");
  press(line.field(), Qt::Key_Z, QString(), Qt::ControlModifier);
  check(line.field()->text() == QStringLiteral("arc"), "Ctrl+Z does not undo the text's edit");
  press(line.field(), Qt::Key_Y, QString(), Qt::ControlModifier);
  check(line.field()->text() == QStringLiteral("ar"), "Ctrl+Y does not redo the text's edit");
  press(line.field(), Qt::Key_F7, QString(), Qt::AltModifier);
  check(line.field()->text() == QStringLiteral("arc"), "the user's own Undo key does not undo the text's edit");
  // A letter stays typed text, also one bound to Redo.
  line.field()->clear();
  check(takesOffer(line.field(), Qt::Key_L, QStringLiteral("l")), "a letter bound to Redo is not typed");
  press(line.field(), Qt::Key_L, QStringLiteral("l"));
  check(line.field()->text() == QStringLiteral("l"), "a letter bound to Redo does not reach the field");
  line.field()->clear();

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

  // While a job holds the model an input waits and is sent once, later
  // (mitcad#6114); its answer is shown then.
  std::function<void()> waiting;
  line.setWaits([&waiting](std::function<void()> give) {
    waiting = std::move(give);
    return true;
  });
  const qsizetype sentBefore = sent.size();
  const int responsesBefore = responses;
  line.field()->setText(QStringLiteral("objects"));
  emit line.field()->returnPressed();
  check(sent.size() == sentBefore && responses == responsesBefore && waiting, "an input was sent while the model was held");
  if (waiting) {
    waiting();
  }
  check(sent.size() == sentBefore + 1 && responses == responsesBefore + 1 &&
            sent.last().value(QStringLiteral("text")).toString() == QStringLiteral("objects"),
        "the input that waited was not sent once");

  // An answer without history lines (the app's own commands on the line, a
  // refusal): the line writes them as the core does (mitcad#5239).
  DraftCommandLine own;
  QJsonObject reply = probePrompt(QStringLiteral("First corner"), QStringLiteral("0,0"), true);
  own.setBackend([&reply](const QJsonObject&) { return reply; });
  own.field()->setText(QStringLiteral("pts"));
  emit own.field()->returnPressed();
  own.givePoint(QPointF(1.5, -2.0));
  emit own.promptLabel()->linkActivated(QStringLiteral("option:close"));
  own.giveSelection({QStringLiteral("2A"), QStringLiteral("2B")});
  reply = QJsonObject{{QStringLiteral("message"), QStringLiteral("Nothing was placed.")},
                      {QStringLiteral("ended"), QStringLiteral("cancelled")}};
  own.cancel();
  const QString asked = QStringLiteral("First corner [Close/A<B] <0,0>: ");
  check(own.historyLines() ==
            QStringList({QStringLiteral("Command: pts"), asked + QStringLiteral("1.5,-2"), asked + QStringLiteral("Close"),
                         asked + QStringLiteral("2 selected"), asked + QStringLiteral("*Cancel*"),
                         QStringLiteral("Nothing was placed.")}),
        "an answer without history lines gets them from the line");

  // The history shown (mitcad#5239): over the lower left of the drawing
  // area, hidden until it is asked for.
  QWidget host;
  host.resize(800, 600);
  QWidget sheet(&host);
  sheet.setGeometry(100, 50, 600, 400);
  QWidget model(&host);
  model.setGeometry(0, 0, 300, 200);
  model.hide();
  DraftCommandHistory history(&own, {&sheet, &model}, 12, &host);
  check(!history.isOpen() && !own.historyButton()->isChecked(), "nothing of the history shows until it is asked for");
  check(own.historyButton()->toolTip().contains(QStringLiteral("(F2)")) && own.historyButton()->toolTip().size() <= 100,
        "the button's tooltip names its key");
  // F2 with the keys in the field or in the drawing area.
  check(takesOffer(own.field(), Qt::Key_F2) && takesOffer(&sheet, Qt::Key_F2) && !history.isOpen(),
        "F2's shortcut offer is taken, which opens nothing yet");
  check(!takesOffer(&sheet, Qt::Key_Escape), "Esc in the drawing area stays the drawing's");
  press(own.field(), Qt::Key_F2);
  check(history.isOpen() && own.historyButton()->isChecked(), "F2 opens the history and checks its button");
  check(history.geometry() == QRect(112, 198, 560, 240), "it lies over the lower left of the drawing area");
  check(history.shownText() == own.historyLines().join(QLatin1Char('\n')), "it shows every line, oldest first");
  press(&sheet, Qt::Key_F2);
  check(!history.isOpen() && !own.historyButton()->isChecked(), "F2 again closes it");
  own.historyButton()->click();
  check(history.isOpen() && own.historyButton()->isChecked(), "the button opens it");
  // A command goes on while it shows, its lines added.
  reply = probePrompt(QStringLiteral("Radius"), QString(), false);
  own.field()->setText(QStringLiteral("9"));
  emit own.field()->returnPressed();
  check(history.isOpen() && history.shownText().endsWith(QStringLiteral("\nCommand: 9")),
        "an input's lines are added while it shows");
  // Read-only; the window's shortcuts stay out of its text, and Select All
  // and Copy take it all.
  check(history.text()->isReadOnly(), "the history's text cannot be changed");
  check(takesOffer(history.text(), Qt::Key_C, QString(), Qt::ControlModifier) &&
            takesOffer(history.text(), Qt::Key_E, QStringLiteral("e")),
        "Copy and typed letters run no shortcut of the window's");
  check(!takesOffer(history.text(), Qt::Key_Z, QString(), Qt::ControlModifier),
        "the history's text takes Undo's key from the window (mitcad#6791)");
  press(history.text(), Qt::Key_A, QString(), Qt::ControlModifier);
  press(history.text(), Qt::Key_C, QString(), Qt::ControlModifier);
  check(QGuiApplication::clipboard()->text() == own.historyLines().join(QLatin1Char('\n')),
        "Select All and Copy give the whole history");
  // A character typed in it goes to the command line; Space does not.
  const QString before5239 = history.shownText();
  press(history.text(), Qt::Key_7, QStringLiteral("7"));
  press(history.text(), Qt::Key_Space, QStringLiteral(" "));
  check(own.field()->text() == QStringLiteral("7") && history.shownText() == before5239,
        "a character typed in the history goes on to the field");
  // Esc in the field ends the running command first, then closes it.
  reply = QJsonObject{{QStringLiteral("ended"), QStringLiteral("cancelled")}};
  press(own.field(), Qt::Key_Escape);
  check(history.isOpen() && own.runningCommand().isEmpty(), "Esc in the field ends the command, the history stays");
  const qsizetype ended = own.historyLines().size();
  press(own.field(), Qt::Key_Escape);
  check(!history.isOpen() && own.historyLines().size() == ended, "Esc in the idle field closes the history alone");
  own.historyButton()->click();
  press(history.text(), Qt::Key_Escape);
  check(!history.isOpen() && own.historyLines().size() == ended, "Esc in the history closes it");
  own.historyButton()->click();
  history.closeButton()->click();
  check(!history.isOpen() && !own.historyButton()->isChecked(), "its close button closes it");
  // Over the Model tab's drawing area while that is shown, no larger than it.
  sheet.hide();
  model.show();
  press(&model, Qt::Key_F2);
  check(history.geometry() == QRect(12, 12, 276, 176), "it keeps within the drawing area shown");
  // The drawing closed under it.
  QHideEvent gone;
  QCoreApplication::sendEvent(&own, &gone);
  check(!history.isOpen(), "it closes with the drawing");
  return failures;
}
MITCAD_UNIT_TEST(draftCommandLineTests);
