// SPDX-License-Identifier: MIT
// The 2D drafting command line (mitcad#4735, docs/ui-conventions.md "The
// drafting command line"): a field over the core's command state machine
// (core/drafting/src/command), shared Qt on every platform. It shows the
// running command's prompt with its default in <…> and its options as
// links (the default grey in the empty field too), completes command
// names and options as they are typed, and sends each input as the
// command line's JSON input form (core/model-api/src/reference/drafting.md, "The
// command line") to its backend, showing the response it gets back.
// Enter and Space (but where a text is asked) send what is typed, an
// empty field repeating the last command; Esc ends the command, keeping
// what it did; Backspace in an empty field takes back the last value.
// Up and Down step through the texts typed in this session, newest first
// (mitcad#5228); the command history's lines each response adds are kept
// (the last 1 000), and what U, Undo or Redo typed asks of the undo stack
// is handed on (undoAsked, redoAsked). A button at the field's end opens
// the history (DraftCommandHistory, mitcad#5239). With nothing typed, Undo
// and Redo by their keys are the window's, and Delete with no command
// running asks for the selection to be erased (eraseAsked, mitcad#6791).
#pragma once

#include <QJsonObject>
#include <QKeySequence>
#include <QList>
#include <QPair>
#include <QPointF>
#include <QStringList>
#include <QWidget>

#include <functional>
#include <optional>

class QCompleter;
class QKeyEvent;
class QLabel;
class QLineEdit;
class QStringListModel;
class QToolButton;

namespace mitcad {

class DraftCommandLine : public QWidget {
  Q_OBJECT
public:
  // Sends one input ({"input": "text", ...}) to the drawing's command line
  // and returns its response ({"command", "prompt", "message", "ended"}).
  using Backend = std::function<QJsonObject(const QJsonObject& input)>;

  explicit DraftCommandLine(QWidget* parent = nullptr);

  void setBackend(Backend backend);
  // Whether an input waits because a job holds the model (mitcad#6114):
  // `give` is then called later, once, and sends it. Not set: none does.
  using Waits = std::function<bool(std::function<void()> give)>;
  void setWaits(Waits waits);
  // The window's own keys of Undo (`undo`) or Redo as configured now
  // (mitcad#6791): with nothing typed they are left to the window, with
  // text in the field they edit it. Not set: the platform's standard keys.
  using HistoryKeys = std::function<QList<QKeySequence>(bool undo)>;
  void setHistoryKeys(HistoryKeys keys);
  // Whether a key is one of these or the platform's own of Undo or Redo; a
  // typed character, Delete and Backspace never are.
  bool isHistoryStep(const QKeyEvent* key) const { return historyKey(key) != HistoryKey::None; }
  // The drafting commands' names and aliases a typed name completes to
  // while no command runs.
  void setCommandNames(const QStringList& names);
  // Where the pointer is in the drawing (mm), the direction of a typed
  // direct distance; none when it is outside the drawing area.
  void setPointer(std::optional<QPointF> pointer);

  // Inputs from the drawing area: a click (snapped already) and the
  // entities selected, by handle.
  void givePoint(QPointF at);
  void giveSelection(const QStringList& handles);
  // An entity picked at a point, for a step that asks for one entity (a
  // modify command's object, mitcad#4742).
  void givePick(const QString& handle, QPointF at);
  // A text given whole (mitcad#4744): the in-place text editor's, its
  // line breaks kept; a command's name while none runs starts it.
  void giveText(const QString& text);
  // Esc in the drawing area: ends the running command, keeping what it
  // has done.
  void cancel();

  // Delete, in the field or in the drawing area (mitcad#6791): with no
  // command running and nothing typed, eraseAsked and true; false when the
  // key is the running command's or the typed text's.
  bool askErase();

  // Shows a response: the prompt and its options, the default, a refusal.
  void showResponse(const QJsonObject& response);
  // The view's selection changed at a selection prompt (mitcad#4739): its
  // default, how many are selected, shown again.
  void showSelectedCount(int count);

  // What the line shows, for the tests and the accessibility tree.
  QString runningCommand() const { return command_; }
  QString promptText() const { return promptText_; }
  // The default as the prompt shows it in <…>; empty without one.
  QString defaultText() const { return default_; }
  // What the step asks for (point, distance, angle, number, text,
  // selection, choice).
  QString ask() const { return ask_; }
  // The DXF types an entity step takes (LINE, LWPOLYLINE, ...; empty:
  // any), mitcad#5351: a click picks the nearest entity of these.
  QStringList pickTypes() const { return pickTypes_; }
  QStringList optionIds() const;
  QString message() const;
  QLineEdit* field() const { return field_; }
  // The height the strip takes on when a command first asks (its
  // prompt's and its message's lines, mitcad#5381); 0 once they keep
  // their room. The drawing area's fits leave it free until then.
  int roomAhead() const;
  QLabel* promptLabel() const { return prompt_; }
  // The texts typed and sent in this session, oldest first (mitcad#5228),
  // which Up and Down recall.
  QStringList typedInputs() const { return typed_; }
  // The command history (mitcad#5228): the prompts with their answers and
  // what the line said, the last kHistoryLines, oldest first.
  QStringList historyLines() const { return history_; }
  // The small button at the field's end that shows and hides the command
  // history, checked while it shows (mitcad#5239, DraftCommandHistory).
  QToolButton* historyButton() const { return historyButton_; }
  static constexpr int kHistoryLines = 1000;

signals:
  // Every response, after it is shown: the drawing changed or a command
  // ended (the view repaints, the undo stack moves).
  void responded(const QJsonObject& response);
  // U or Undo typed (mitcad#5228): the undo stack takes back `steps`
  // steps, as the Drawing workspace's Undo does each.
  void undoAsked(int steps);
  // Redo typed (mitcad#5228): as the Drawing workspace's Redo.
  void redoAsked();
  // Delete or Backspace with no command running and nothing typed
  // (mitcad#6791): the drafting selection is to be erased.
  void eraseAsked();
  // Lines a response added to the command history (mitcad#5239).
  void historyAdded(const QStringList& lines);
  // The strip is about to change its height (mitcad#5381): its prompt's
  // or its message's line shown or hidden while they keep no room yet
  // (before the first command has asked). The drawing area above it
  // keeps the drawing in its place as its bottom edge moves.
  void stripResizing();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // What a key asks of an undo stack: the window's, or the typed text's.
  enum class HistoryKey { None, Undo, Redo };
  HistoryKey historyKey(const QKeyEvent* key) const;
  void send(const QJsonObject& input);
  void answer(const QJsonObject& input);
  void submit();
  void takeOption(const QString& link);
  void showPrompt();
  void updateCompletion();
  // Up (older) or Down (newer) through the typed inputs (mitcad#5228).
  void recall(bool older);
  // The history line of an input whose answer brings none: the prompt it
  // answers as shown now, and the answer, as the core writes it
  // (mitcad#5239).
  QString askedLine(const QJsonObject& input) const;
  // A response's history lines and undo request (mitcad#5228).
  void takeHistory(const QJsonObject& response);

  QLabel* prompt_ = nullptr;
  QLabel* message_ = nullptr;
  QLineEdit* field_ = nullptr;
  QToolButton* historyButton_ = nullptr;
  QCompleter* completer_ = nullptr;
  QStringListModel* completions_ = nullptr;
  Backend backend_;
  Waits waits_;
  HistoryKeys historyKeys_;
  std::optional<QPointF> pointer_;
  QStringList commandNames_;
  QString command_;
  QString promptText_;
  QString default_;
  QString ask_;
  QStringList pickTypes_;
  QList<QPair<QString, QString>> options_; // id, name
  // The input history (mitcad#5228): the texts typed, oldest first; the
  // one Up or Down shows (-1: none, the field holds what was being
  // typed, kept in `editing_`).
  QStringList typed_;
  int recalled_ = -1;
  QString editing_;
  // The command history's lines, oldest first.
  QStringList history_;
};

} // namespace mitcad
