// SPDX-License-Identifier: MIT
#pragma once

#include "framework/Selection.hpp"

namespace mitcad {

// Where a click hit a picked entity (SelectionItem::at, in its component's
// coordinates) kept with the entity itself (mitcad#3410, GitHub
// mitcad/Mitcad#1152): a leader annotation (Note, Datum Label, Feature
// Control Frame, Hole Callout, Material Note, Process Note) points its
// arrow there when the entity's geometry gives no point of its own, as on a
// free-form face.

// A right click on `hit` (the view's context-menu target, with where it
// hit) gives the entries of `selection` that are the same entity (kind,
// owner, name and occurrence) and have no point yet that point; an entry
// with a point keeps it. A body or component selected whole is another
// entity than its face and takes nothing. True when an entry was filled.
bool fillHitPoint(Selection& selection, const SelectionItem& hit);

// A leader input's pick clicked again (CommandSession::picked with
// InputDef::keepOnRepick): its entries that are the same entity as
// `picked` take the new click's point, so that a repick moves the arrow
// there or gives it the point it lacked. A click without a point changes
// nothing. True when an entry's point changed.
bool moveHitPoint(Selection& entries, const SelectionItem& picked);

} // namespace mitcad
