// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QFrame>
#include <QString>
#include <QStringList>

#include "Command.hpp"

class QLabel;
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
  // Docked one's (a framed panel).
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
  // The row the pointer is over in the 3D view (mitcad#3551: a line or a
  // callout row of Measure's readout), drawn in the hovered row's fill;
  // empty: none. Logs "Panel <command> result <key> highlighted" or "…
  // result highlight none" when it changes.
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

private:
  struct Row {
    QString key; // "Distance", or "1 Radius" in the first pick's group
    QString value;
    QLabel* name = nullptr;
    QLabel* text = nullptr;
    ValueLine* line = nullptr;
    int group = -1; // the group it is in, -1: the pair's values
  };

  // The rows of `values` in `column`, their names in one column.
  void addRows(QVBoxLayout* column, const std::vector<Inspection::Value>& values, int group);
  void menu(const QString& key, const QString& value, const QPoint& global);
  void fold(int group, bool folded);

  QString m_command;
  std::vector<Row> m_rows;
  std::vector<QToolButton*> m_headers;
  std::vector<QWidget*> m_bodies;
  std::vector<bool> m_folded; // by group, kept across answers
  QWidget* m_content = nullptr; // made again for each answer
  std::function<void(const QString&, bool)> m_rowHovered;
  std::function<void(const QString&)> m_rowClicked;
  QString m_highlighted; // setHighlighted's row
};

} // namespace mitcad
