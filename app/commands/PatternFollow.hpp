// SPDX-License-Identifier: MIT
// What Pattern's Pattern to Follow takes (mitcad#3111, mitcad#4158,
// mitcad#4206; app/COMMANDS.md "Refused queries of items no longer there"):
// a Rectangular, Circular or Path Pattern, or a Pattern at Points, picked
// in the timeline or through a face one of them made. Asked on hover and
// pick; a feature the model does not know is not one to follow, and the
// model's refusal of it does not leave the pointer's handler. Plain Qt Core
// and the command context's interface (read by the unit test
// pattern_follow).
#pragma once

#include <QString>

#include "../framework/Command.hpp"
#include "../framework/Selection.hpp"

namespace mitcad::cmd {

// The feature a Pattern to Follow pick stands for: the picked feature, or
// the feature that made the picked face; empty when there is none.
QString followedFeature(const SelectionItem& item);

// Whether feature `uid` is a pattern components can follow: false for an
// empty uid, a feature of another type, and one the model refuses (not in
// the design, or deleted since).
bool followablePattern(const QString& uid, const CommandContext& context);

// Whether the Pattern to Follow input takes the pick.
bool followablePick(const SelectionItem& item, const CommandContext& context);

} // namespace mitcad::cmd
