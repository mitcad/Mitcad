// SPDX-License-Identifier: MIT
#pragma once

// Where a pick puts a point, in the design and in words, as a joint origin
// on it puts its frame's origin (JointCommands.cpp, reference/assemblies.md
// "Kinds and frames"): a vertex or a point itself, a circular edge its
// centre, a straight edge its middle, a planar face its middle on its
// plane. Move/Copy's points use it for the marker of what a click would
// take (mitcad#5474), with the captions of Joint's (mitcad#4350).

#include <optional>

#include <QString>

#include <gp_Pnt.hxx>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

// The point, from the model's `joint_frame` query at the marker, in the
// design; none when the model gives no frame for the pick.
std::optional<gp_Pnt> originPointOf(const SelectionItem& item, const CommandContext& context);

// The caption of a hover's marker on the pick: Point, Circle center, Edge
// midpoint, Face center, ...
QString originPointCaption(const SelectionItem& item);

} // namespace mitcad::cmd
