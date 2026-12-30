// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QFrame>
#include <QHash>
#include <QRect>
#include <QString>
#include <QStringList>

#include "Command.hpp"

class QEvent;
class QHBoxLayout;
class QKeyEvent;
class QLabel;
class QPaintEvent;
class QPushButton;
class QToolButton;
class QVBoxLayout;

namespace mitcad {

class ValueLine;

// A dynamic property of each row's value label and each group's header:
// the name its place is logged under, without " at x,y" ("Panel <command>
// result <key>", "Panel <command> result group <n>"). The UI tests' driver
// finds the widget of a logged place by it, to scroll a row the panel's page
// shows out of view into it before the pointer goes there (0.80.0 on macOS).
inline constexpr char kResultPlaceProperty[] = "mitcadResultPlace";

// An inspection's answer as rows of a name and a value (Inspection::values
// and groups; Measure, mitcad#1010; app/COMMANDS.md "Measure's panel"):
// the pair's values first, the main one in a larger type, then a group for
// each pick under a header that folds it ("Selection 1: cylindrical
// face"). Every row of the card shares one name column (the groups' indent
// counted) and one decimal axis (mitcad#4540, framework/AlignedValues): a
// value's integer part ends at the axis, its sign left of its digits, its
// unit in a column of its own after the longest fraction, ° and % against
// the number, in tabular digits; the main value on the same axis in its
// own type; text that is no number with a unit (a point, a word) at the
// values' left edge. The axis is measured over every group, folded ones
// too. Each row is one line, never wrapped or cut; where the card is too
// narrow for its names and the values' block (coordinates far from the
// origin, or a large font) every row's value goes on a line of its own
// under its name, never some rows only, and each row asks for both lines'
// height in its size hints as well as in heightForWidth (mitcad#2956). The
// value stays a label of the whole text (its accessible text). A right
// click on a row offers Copy, which puts its value (number and unit) on
// the clipboard; of Measure's "25.4 mm (1.000 in)" the design's unit only
// (mitcad#4288, withoutOtherUnit).
//
// Logged for the UI tests: the rows as they are set ("Panel <command>
// result values: Distance = 40 mm, Angle = 0°", "Panel <command> result
// Selection 1: cylindrical face: Diameter = 10 mm, …"); with the panel's
// places "Panel <command> result <name> at x,y" (a group's rows "Panel
// <command> result <n> <name> at x,y", "… out of sight" while folded; its
// header "Panel <command> result group <n> at x,y"), the decimal axis of
// the rows on it "Panel <command> result decimal axis x <x …>, units x <x
// …>|none: <name>, …" (one x each where they share it), and whether every
// row fits its line: "Panel <command> result: <n> rows, one line each", or
// "…, under their names: <name>, …" and "…, cut: <name> (<needed> of
// <width>)" (a row lower than its lines: "<name> height (<needed> of
// <height>)"). A click on a header logs "Panel <command> result group <n>
// folded|unfolded", Copy "Panel <command> result copied <name>: <value>".
// A row with places (Inspection::Value::places, mitcad#1979) calls
// setRowHovered's function with its key while the pointer comes over it
// (true) and leaves it (false); a group with places (Inspection::Group::
// places, mitcad#3702: a chain's curves) calls it with "group <n>" while
// the pointer is over its header.
// An answer with column titles (Inspection::columns, mitcad#5423:
// Interference's Pair and Volume) shows them in a header line above its
// rows, logged "Panel <command> result header <title> at x,y"; a sortable
// one's second title is a button whose arrow points down while the rows
// are largest first and up while they are reversed, its click logged
// "Panel <command> result sorted: largest first|smallest first". Its
// actions (Inspection::actions: Isolate) are buttons under the rows.
// An answer's row commands (Inspection::rowCommands, mitcad#7242:
// Interference's Accept Overlap…) are entries of the rows' context menu and
// buttons, off with the reason in their tooltip while no row they are for is
// chosen. A row's detail is a smaller line under it, an answer's summary a
// line above the rows, logged "Panel <command> result summary: <text>". A
// group folded at first (Inspection::Group::folded) and one with a key stay
// as the user left them. With a copy text the menu has Copy All, logged
// "Panel <command> result copied all: <n> lines".
// An answer with row commands is reached with the keyboard too (mitcad#7579),
// a click leaving the keyboard where it is: Tab stops at the list's rows (one
// stop: the row last had, else the chosen one, else the first), at each
// group's header, an unfolded group's rows and the buttons. Up, Down, Home
// and End go from row to row and header to header. Space chooses a row as a
// click does and Shift+Space or Ctrl+Space beside those chosen, logged "Panel
// <command> result <key> chosen with the keyboard"; the Menu key and
// Shift+F10 open the row's context menu; Space folds and unfolds a group.
// Enter and Esc stay the panel's. The row (its smaller line with it) or the
// header that has the keyboard has a ring in the accent around it, where
// hover and a chosen row fill theirs. A new answer keeps the keyboard at the
// same row, header or button, else at what took its place. A row's
// accessible name is its name, its value and its smaller line; it is a list
// item, selected while it is chosen. The title that sorts the rows is a stop
// of its own before the list (mitcad#7584), with the headers' ring: Space
// there sorts the other way and the keyboard stays on it, Down goes to the
// first row. Its accessible description is the order now.
class ResultRows : public QFrame {
  Q_DECLARE_TR_FUNCTIONS(mitcad::ResultRows)

public:
  explicit ResultRows(const QString& command, QWidget* parent = nullptr);
  // The rows of an answer; none empties it and hides it. A group folded
  // stays folded for the next answers.
  void set(const Inspection& result);
  bool isEmpty() const { return m_rows.empty(); }
  QStringList places() const;
  // The Floating layout's look (a rounded, lightly tinted box) or the
  // Docked one's (a framed panel). The box is painted, not a style sheet
  // (mitcad#4674): a sheet fixes the palettes of every widget under it, so
  // that the rows would keep their colors across a theme change and a
  // highlighted row's text would not reach its labels.
  void setFloatingStyle(bool floating);
  // The lines set() logs for an answer's rows ("Panel <command> result
  // values: …", "Panel <command> result <group title>: …"); the AppKit
  // command form logs its rows with them too (mitcad#1354).
  static void logRows(const QString& command, const Inspection& result);
  // Called with a row's key ("Minimum distance", "1 Radius") as the
  // pointer comes over a row that has places and leaves it.
  void setRowHovered(std::function<void(const QString&, bool)> hovered) { m_rowHovered = std::move(hovered); }
  // Called with a row's link (Inspection::Value::link, mitcad#2638) when a
  // row that has one is clicked with the left button; logged "Panel
  // <command> result <name> clicked: <link>".
  void setRowClicked(std::function<void(const QString&)> clicked) { m_rowClicked = std::move(clicked); }
  // Called with a row's key when Make Parameter… is chosen in its context
  // menu (mitcad#4708): offered beside Copy on the rows that have a
  // parameter (Inspection::Value::parameter, Measure's values) while this
  // is set.
  void setRowParameter(std::function<void(const QString&)> make) { m_rowParameter = std::move(make); }
  // Called with a row's key when a row that has an emphasis or marks
  // (Inspection::Value, mitcad#5423: Interference's pair) is clicked with
  // the left button; logged "Panel <command> result <key> clicked". Such a
  // row also calls setRowHovered's function as the pointer comes and goes.
  // `beside`: Ctrl or Shift was held in an answer with row commands, the
  // rows chosen before stay chosen (mitcad#7242).
  void setRowChosen(std::function<void(const QString&, bool beside)> chosen) { m_rowChosen = std::move(chosen); }
  // Called with a row command's id (Inspection::rowCommands, mitcad#7242)
  // and the keys of the rows it is for, when it is chosen in a row's
  // context menu (for the chosen rows when the row is one of them) or its
  // button is clicked; logged "Panel <command> result command <label>:
  // <key>, …".
  void setRowCommand(std::function<void(const QString&, const QStringList&)> run) { m_rowCommand = std::move(run); }
  // The rows chosen now, by their keys: the row commands' buttons follow
  // them, and several are all drawn in the hovered row's colors, logged
  // "Panel <command> result rows chosen: <key>, …".
  void setChosen(const QStringList& keys);
  // Called with an action's index when its button under the rows is
  // clicked (Inspection::actions, mitcad#5423: Interference's Isolate);
  // logged "Panel <command> result action <label> clicked".
  void setActionClicked(std::function<void(int)> clicked) { m_actionClicked = std::move(clicked); }
  // Whether the rows of a sortable answer (Inspection::sortable) are shown
  // in reverse, smallest first: a click on the header's second title
  // toggles it, kept for the next answers.
  bool reversed() const { return m_reversed; }
  // The row the pointer is over in the 3D view (mitcad#3551: a line or a
  // callout row of Measure's readout), drawn in the hovered row's fill,
  // HoverFill, with its labels in its partner Text (mitcad#4674), both of
  // the surface the card is drawn on (its first ancestor with an opaque
  // window, not a translucent tint) and painted again
  // in the new theme's pair when the palette changes; empty: none, the
  // row's colors inherited again. Logs "Panel <command> result <key>
  // highlighted" or "… result highlight none" when it changes, and each
  // time the row is painted "… result <key> highlight: HoverFill #…, Text
  // #… of the dark|light surface; drawn fill #…, name #…, value #…"
  // (mitcad#4780: the colors its fill and labels took).
  void setHighlighted(const QString& key);
  // Where a row's value is drawn on the card's decimal axis (mitcad#4540),
  // in this widget's coordinates; nothing for a row under its name or out
  // of sight.
  struct ValuePlace {
    int left = 0;     // the values' block's left edge: a text that is no number starts here
    int integer = -1; // the integer part's first character (its sign); -1: no number
    int axis = -1;    // the decimal separator (an integer's end); -1: no number
    int unit = -1;    // the unit's column; -1: none
  };
  std::optional<ValuePlace> valuePlace(const QString& key) const;
  // A stop of Tab in an answer with row commands (mitcad#7579) and what the
  // log calls it: "header <title>", "result <key>", "group <n>", a button's
  // text.
  struct TabStop {
    QWidget* widget = nullptr;
    QString id;
  };
  // The stops shown now, from top to bottom; none in an answer without row
  // commands.
  std::vector<TabStop> tabStops() const;
  // Called with the stop that has the keyboard as Tab is pressed there
  // (`back`: Shift+Tab): the panel steps to its next stop. False, and while
  // none is set: Qt's own Tab.
  void setTabPressed(std::function<bool(QWidget*, bool back)> pressed) { m_tabPressed = std::move(pressed); }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void changeEvent(QEvent* event) override;
  void paintEvent(QPaintEvent* event) override;

private:
  struct Row {
    QString key; // "Distance", or "1 Radius" in the first pick's group
    QString value;
    QLabel* name = nullptr;
    QLabel* text = nullptr;
    ValueLine* line = nullptr;
    QLabel* detail = nullptr; // its smaller line, if any
    bool choosable = false;   // a click chooses it (Inspection::Value::emphasis, marks)
    int group = -1; // the group it is in, -1: the pair's values
    bool parameter = false; // it offers Make Parameter… (mitcad#4708)
    QStringList commands;   // the row commands it offers (mitcad#7242)
  };
  struct CommandButton {
    QPushButton* button = nullptr;
    Inspection::RowCommand command;
  };

  // The rows of `values` in `column`, their names in one column.
  void addRows(QVBoxLayout* column, const std::vector<Inspection::Value>& values, int group);
  void menu(const QString& key, const QString& value, bool parameter, const QPoint& global);
  void fold(int group, bool folded);
  // What a group's folding is remembered by (Inspection::Group::key).
  static QString foldKey(const Inspection::Group& group, int index);
  // The row commands (mitcad#7242): their buttons for the rows of `group`
  // (-1: under all the rows) into `line`, the rows one is for now (none:
  // it cannot be done), its call, and the buttons' state.
  int addCommandButtons(QHBoxLayout* line, int group);
  QStringList targetsOf(const Inspection::RowCommand& command) const;
  void runCommand(const Inspection::RowCommand& command, const QStringList& keys);
  void updateCommandButtons();
  // A row chosen as a click or its key asks; `beside`: with those chosen.
  void choose(const QString& key, bool beside);
  // The keyboard in an answer with row commands (mitcad#7579).
  bool takesKeyboard() const { return !m_answer.rowCommands.empty(); }
  // The rows and headers Up and Down go through, from top to bottom.
  std::vector<QWidget*> keyboardOrder() const;
  const Row* rowOf(const QObject* line) const;
  // A group's header or the title that sorts the rows.
  bool isHeader(const QObject* widget) const;
  // The row of `group` that Tab stops at; null without one.
  const Row* tabRow(int group) const;
  bool pressKey(QWidget* stop, const QKeyEvent& key);
  void openRowMenu(const Row& row);
  // Scrolls the page of the panel so that a row or a header is seen.
  void reveal(const QWidget* stop) const;
  // The row (with its smaller line) or the header, in this widget.
  QRect stopArea(const QWidget* stop) const;
  void paintFocus();
  // Where the keyboard is in the rows, to be there again in a new answer.
  struct KeyboardPlace {
    enum class At { None, Row, Header, Button };
    At at = At::None;
    QString key;       // a row's name, a button's object name
    QString groupKey;  // foldKey of the group it is in; empty: the list
    int index = 0;     // a row's place in its group
  };
  KeyboardPlace keyboardPlace() const;
  void restoreKeyboard(const KeyboardPlace& place);
  void giveKeyboard(QWidget* stop);
  QString groupKeyOf(int group) const;
  // The highlighted row's fill and text, the others' inherited colors.
  void paintHighlight();

  QString m_command;
  std::vector<Row> m_rows;
  std::vector<QToolButton*> m_headers;
  std::vector<QWidget*> m_bodies;
  std::vector<bool> m_folded; // by group
  QHash<QString, bool> m_foldedBy; // by foldKey, as the user left them, kept across answers
  std::vector<CommandButton> m_commandButtons;
  std::vector<QPushButton*> m_actionButtons;
  QStringList m_chosen; // setChosen's rows
  QString m_keyboardRow; // the key of the row that had the keyboard last
  bool m_restoring = false; // restoreKeyboard is at work: the new rows are not laid out yet
  QWidget* m_content = nullptr; // made again for each answer
  std::function<void(const QString&, bool)> m_rowHovered;
  std::function<void(const QString&)> m_rowClicked;
  std::function<void(const QString&)> m_rowParameter;
  std::function<void(const QString&, bool)> m_rowChosen;
  std::function<void(const QString&, const QStringList&)> m_rowCommand;
  std::function<void(int)> m_actionClicked;
  std::function<bool(QWidget*, bool)> m_tabPressed;
  // The header line's titles (Inspection::columns, mitcad#5423), the
  // second one a button where the rows sort; null when none.
  QLabel* m_nameTitle = nullptr;
  QToolButton* m_sortTitle = nullptr;
  bool m_reversed = false; // a sortable answer's rows smallest first, kept across answers
  Inspection m_answer; // the answer shown, laid out again in the other order
  QString m_highlighted; // setHighlighted's row
  bool m_highlightPending = false; // painted again after a palette change
  bool m_floating = false;         // setFloatingStyle's look: the painted box
};

} // namespace mitcad
