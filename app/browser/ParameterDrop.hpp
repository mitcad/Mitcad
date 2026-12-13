// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QRect>
#include <QRectF>
#include <QString>

namespace mitcad {

// A row of the Parameters table as a drop of dragged user parameters sees
// it (mitcad#2180, mitcad#4501): what the dialog stores in its roles.
struct ParameterDropRow {
  // The key of the section the row is in: "users" (User Parameters with
  // No grouping), "grouped" (User Parameters or Parameters grouped by
  // model location or by name, mitcad#3255), "favorites" (Published),
  // "models" (Model Parameters).
  QString section;
  // The section's own row (a top-level row).
  bool sectionRow = false;
  // A group's row: the group's path ("Cabinet/Doors"); empty for others.
  QString group;
  // A parameter's row (or the empty row for a new parameter): the group
  // it is in; empty when it is directly under User Parameters.
  QString inGroup;
};

// The group dragged user parameters go into when they are let go on `row`
// (none: blank space under the rows): a group's row its group, nested ones
// too; a parameter's row its group; User Parameters' own row, or a row
// directly under it, User Parameters itself (an empty path). Refused
// (none) for a drag from anywhere else than the table itself (`ownDrag`),
// for blank space, and outside User Parameters with No grouping: the
// Published and Model Parameters sections and the grouped views, whose
// headings are no groups. The frame of the drag (green or red) and the
// move on release both ask this, so they always agree.
std::optional<QString> parameterDropGroup(bool ownDrag, const std::optional<ParameterDropRow>& row);

// The frame around the row the pointer is over during such a drag, as the
// Browser's frame around a row a drag goes into: from the branch's room
// left of the row's indented `row` rectangle (`indentation` wide) to the
// viewport's right edge, 1 px inside the row's top, kept inside the
// viewport (`viewportWidth`) when the rows are scrolled sideways or wider
// than the view. Empty for an empty row.
QRectF parameterDropFrame(const QRect& row, int indentation, int viewportWidth);

} // namespace mitcad
