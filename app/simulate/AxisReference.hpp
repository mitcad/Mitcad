// SPDX-License-Identifier: MIT
// The geometry a support's or load's axis follows (app/COMMANDS.md "The
// Simulate workspace: axes that follow the design"): the Pin, Moment,
// Bearing Load and Rotation panels write the face, axis or edge their axis
// was picked by beside its numbers, and read it back into the Axis row.
#pragma once

#include "../framework/Command.hpp"
#include "../framework/Selection.hpp"

#include <QJsonObject>

namespace mitcad::simulate {

// `from` as an item's `axis_reference`: its reference and the occurrence it
// was picked in.
QJsonObject axisReference(const SelectionItem& from);

// An edited item's axis into its panel. The geometry it follows
// (`followed`, invalid when there is none to show) goes into the row "axis",
// unless it is one of the item's own faces: the row is then empty, as when
// the item was made. What the row does not show is kept as "kept_axis", the
// item's `axis` and `axis_reference`.
void loadAxis(const QJsonObject& item, const SelectionItem& followed, CommandState& state);

// Whether the kept axis gives way to that of the faces `item` has now: it
// was one of the faces of the item as it was (`edited`), which is no longer
// picked, or a pin's or a bearing load's typed numbers while other faces are
// picked.
bool keptAxisGivesWay(const QJsonObject& kept, const QJsonObject& edited, const QJsonObject& item);

} // namespace mitcad::simulate
