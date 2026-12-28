// SPDX-License-Identifier: MIT
#pragma once

// The Tool choice of the design commands that ask for a cutter's sizes
// (mitcad#7226): Router Edge, Kerf Cuts, Dogbone and Mortise and Tenon.
//
// Sizes Typed Here first, then the tools that suit the command
// (`cam_cutters`): the design's machines', then the tool libraries' and
// tool cribs' of the project and of My library, each under its place and
// name. A chosen tool fills the size inputs; a size changed by hand after
// it makes them sizes typed here again. The feature keeps the sizes, and
// beside them which tool they came from (its `cutter`: name, place and
// sizes then), which the model never cuts with: a library that changes
// changes no feature. The panel then says that the tool has other sizes
// now and offers to take them. A tool shorter than the cut is deep (the
// preview's `cut_depth`) is listed with that remark.
//
// The design's machines are read with the panel, the libraries' files off
// the UI thread (CommandContext::readAside): they join the list when they
// came. Logged "Cutters of <command>: 2 in the design" and "Cutters of
// <command>: 14 in the libraries".

#include <functional>
#include <memory>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

// The input's id, and its choice for sizes of the user's own.
extern const QString kCutterInput;
extern const QString kCutterTyped;

struct CutterUse {
  QString command; // `cam_cutters`' `for`: router_edge, kerf_cuts, dogbone or mortise_tenon
  // Fills the size inputs from a tool (`{cutter, number, diameter,
  // flute_length, shape}`).
  std::function<void(const QJsonObject& tool, CommandState&, const CommandContext&)> fill;
  // The inputs it fills: one changed by hand is a size typed here.
  QStringList sizes;
  // While the choice is shown; unset: always.
  std::function<bool(const CommandState&)> shown;
};

// The tools read for one panel.
struct CutterList {
  int reading = 0;       // the latest reading: an older one's answer is left
  bool complete = false; // the libraries' tools came
  QJsonArray design;     // `cam_cutters`' groups
  QJsonArray libraries;
};

// A tool of the list by its key; empty when it is not there.
QJsonObject cutterOf(const CutterList& list, const QString& key);
// The choice's options and its picker's rows in a state.
QVector<QPair<QString, QString>> cutterChoices(const CutterList& list, const CommandState& state);
QVector<ChoicePickerRow> cutterRows(const CutterList& list, const CommandState& state);
// What the panel says of the chosen tool: other sizes now (with the button
// that takes them), shorter than the cut, not found; empty else.
InputNote cutterNote(const CutterList& list, const CommandState& state, const QString& unit);

// Adds the choice and its note to `def` before the input `before`, and
// makes its build, load, init, preview and end follow it. Called when the
// rest of `def` is set.
void addCutterChoice(CommandDef& def, const CommandContext& context, const QString& before, CutterUse use);

// Sets a length input from millimetres, as a size the panel worked out.
void setCutterLength(CommandState& state, const QString& id, double millimetres, const CommandContext& context);
void setCutterAngle(CommandState& state, const QString& id, double degrees);

} // namespace mitcad::cmd
