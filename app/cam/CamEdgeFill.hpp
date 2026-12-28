// SPDX-License-Identifier: MIT
// The small edges between the ones picked round an area:
// a click on one more edge brings those between it and the picks before (the
// `cam_edge_path` query), drawn lighter; taking the edge out takes them out
// too. For the picks that must close: a 3-axis operation's Boundary, and
// Pocket's and Adaptive Clearing's Areas.
#pragma once

#include "framework/Command.hpp"

#include <functional>
#include <memory>

#include <QJsonArray>
#include <QJsonObject>

namespace mitcad::cam {

// How the edges are asked for, and what the last asking to order gave.
struct EdgeFill {
  // The model's answer to a `cam_edge_path` query, behind the progress
  // dialog when it takes long; throws ComputationCancelled on its Cancel,
  // rust::Error where the model refuses it.
  std::function<QJsonObject(const QJsonObject&)> ask;
  // The ids of the edges added to order (Close Boundary, Select Path to
  // Here), and of those that lead straight across, until the picks that
  // come of them are in.
  QJsonArray added{};
  QJsonArray across{};
};

// Gives the selection `input` (the operation's "geometry") these edges.
// `anyHeight`: edges at any height, seen from above (a Boundary).
void fillEdges(InputDef& input, bool anyHeight, const std::shared_ptr<EdgeFill>& fill);

// What to say of a Boundary's picks: that they are open, with Close
// Boundary; that they close by edges nobody picked; that some of those go
// straight across a bay. The edges it is about are lit while the pointer is
// over the row.
InputNote boundaryNote(const CommandState& state);

// The row under a Boundary with that note.
InputDef openBoundaryNote(std::function<void()> close);

// The edges of the body `on` is on that lie between the picks and it,
// whatever their length, with `on` itself; throws rust::Error where no edges
// lead to it, and what EdgeFill::ask throws.
Selection edgesTo(const SelectionItem& on, const CommandState& state, EdgeFill& fill, bool anyHeight);

// The edges that close the picked ones; throws as edgesTo().
Selection closingEdges(const CommandState& state, EdgeFill& fill);

} // namespace mitcad::cam
