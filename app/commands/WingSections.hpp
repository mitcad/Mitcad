// SPDX-License-Identifier: MIT
#pragma once

// The Wing panel's rows and its definition (mitcad#7196, docs/wings.md,
// app/COMMANDS.md "Wing"): a wing of one section in the fields it always had,
// one of several as a table of its sections with the selected one's rows
// below it (EditedRows), the root, the wingtip and the halves. Without the
// placement, the handles and the operation, which are WingCommand.cpp's, so
// that a unit test reads it.
//
// The edits of the list are the model's (the query `wing_sections`): the
// panel sends its unsaved definition and is filled from the one it gets
// back, as an edit is from the stored one.

#include <functional>
#include <memory>
#include <optional>
#include <vector>

#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QVector>

#include "../framework/Command.hpp"
#include "../framework/EditedRows.hpp"

namespace mitcad::cmd {

// What the panel's rows take from the command.
struct WingHooks {
  using Handle = std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)>;
  Handle span;
  Handle rootChord;
  Handle chord; // the selected section's station
  // Where the wing is, as its definition has it; empty while it is not
  // placed.
  std::function<QJsonObject(const CommandState&, const CommandContext&)> placement;
  // Where the sections' numbers are in the view (wingSectionPlaces, where
  // the wing's component is seen); unset: none.
  EditedRows::Places sectionPlaces;
  // Picked curves as the path the definition takes; null with the error
  // filled in when they are none.
  std::function<QJsonValue(const Selection&, Built&, const QString& input, const CommandContext&)> path{};
};

struct WingPanel {
  std::shared_ptr<const EditedRows> rows;
  QVector<InputDef> inputs; // between the placement's and the operation's
};
WingPanel wingPanel(const WingHooks& hooks);

// The panel's first section, for a command's init.
void startWing(CommandState& state, const EditedRows& rows);
// Whether the panel shows the wing as a list of sections; else as the one
// panel with the fields of its own (`span`, `tip_chord`, …).
bool wingHasSections(const CommandState& state);
// Whether the chosen wingtip's end lies on a line of the last panel (Tip
// Alignment).
bool wingTipAligned(const CommandState& state);

// The panel's shape into a definition: false with `result`'s error when a
// row still needs something.
bool addWingShape(QJsonObject& def, const CommandState& state, const EditedRows& rows, Built& result);
// A stored wing's shape into the panel.
void loadWingShape(CommandState& state, const EditedRows& rows, const QJsonObject& feature,
                   const CommandContext& context);
// Whether the panel has rows for every profile of a stored wing.
bool wingShapeShowable(const QJsonObject& feature);

// A guided wingtip's two curves (mitcad#7785): the row that picks one and
// the wingtip's field. The path itself is kept beside the picks, as it is
// stored, until they change; the command fills the picks of a stored one.
struct WingGuide {
  QString input;
  QString field;
};
const std::vector<WingGuide>& wingGuides();

// A section edit by the model: `edit` has its `op` and the op's fields. The
// panel is filled from the answer; a refusal is shown by the actions' row.
void editWingSections(CommandState& state, const EditedRows& rows, const QJsonObject& edit, const WingHooks& hooks,
                      const CommandContext& context);

// The quarter chord of a station from the root's, in the root plane's
// coordinates (docs/wings.md "Axes"), `z` against the plane's normal when
// negative, and its chord; from the values, without the small move of a
// twist about another point. The root is the first; NaN where a value is
// missing.
struct WingStation {
  double x = 0.0;
  double y = 0.0;
  double z = 0.0;
  double chord = 0.0;
};
std::vector<WingStation> wingStations(const CommandState& state, const EditedRows& rows);

// Where a click in the view selects a section, from `wing_info`'s answer:
// the leading edge of its outer station, clear of the handles at the quarter
// chord. In the wing's component's coordinates.
std::vector<EditedRows::Place> wingSectionPlaces(const CommandState& state, const EditedRows& rows,
                                                 const QJsonObject& info);

// "span 200, root NACA 2412, tip as the root" for the log, of several
// sections "3 sections, span 1000, …"; with those of an elliptical chord and
// the tip's alignment where there are any.
QString wingShapeText(const CommandState& state, const EditedRows& rows);

} // namespace mitcad::cmd
