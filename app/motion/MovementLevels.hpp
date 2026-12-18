// SPDX-License-Identifier: MIT
#pragma once

// Movement levels of components (mitcad#5279, GitHub mitcad/Mitcad#1701;
// app/COMMANDS.md "Mode: Play, Joints and Full"): how a window lets
// components move, chosen with the Mode button of the Assemble group.
//
//   Play    the window keeps no change: model commands are refused as in a
//           read-only window; a drag poses a component or shows it moved
//           along its joints, view only.
//   Joints  changes are kept, but components move only along their joints,
//           assembly constraints and rigid groups; posing is refused.
//   Full    as before.
//
// The level the user chose is kept; the window's level is the chosen one
// limited by the ceiling: Play always allowed, the root's design policy
// `movement` (joints: not Full; play: not Joints nor Full) and a read-only
// window (not Joints nor Full). When the ceiling drops, the window drops
// to the highest allowed level; when it rises again, the window returns to
// the level chosen. A new window starts with Full chosen, so at the
// highest level allowed. Plain Qt Core: read by the unit test
// movement_levels.

#include <optional>

#include <QString>

namespace mitcad {

enum class MovementLevel { Play = 0, Joints = 1, Full = 2 };

// "play", "joints", "full" (the model's `set_movement_level`), and back
// (`free` an alias of full).
QString movementLevelId(MovementLevel level);
std::optional<MovementLevel> movementLevelFromId(const QString& id);
// The highest level a design policy's `movement` allows ("free", "joints",
// "play"; empty or unknown: free).
MovementLevel movementLevelOfPolicy(const QString& movement);
// Its name as the Mode menu shows it: Play, Joints, Full.
QString movementLevelName(MovementLevel level);
// Its command: assemble.mode_play, assemble.mode_joints, assemble.mode_full.
QString movementLevelCommand(MovementLevel level);
// What it allows, in words (the menu's tooltips and the Help).
QString movementLevelDescription(MovementLevel level);

class MovementLevels {
public:
  // The level the window has now: the chosen one, limited by the ceiling.
  MovementLevel level() const { return m_chosen < ceiling() ? m_chosen : ceiling(); }
  MovementLevel chosen() const { return m_chosen; }
  // The highest level allowed now.
  MovementLevel ceiling() const;
  bool allowed(MovementLevel level) const { return level <= ceiling(); }
  bool readOnly() const { return m_readOnly; }
  MovementLevel policy() const { return m_policy; }

  // The limits now: a read-only window, and the root's policy. True when the
  // window's level changed.
  bool setLimits(bool readOnly, MovementLevel policy);
  // The user's choice. A level the read-only window alone keeps out is kept
  // as chosen (the window takes it once editing starts); one the policy
  // keeps out is not taken. True when the window's level changed.
  bool choose(MovementLevel level);
  // The next allowed level after the window's, Play, Joints, Full and round
  // again (the Cycle Mode command); the window's level when it is the only
  // one allowed.
  MovementLevel next() const;
  // Why `level` cannot be the window's now, in words; empty when it can.
  QString refusal(MovementLevel level) const;
  // The indicator's words beside the edit lock's ("Mode: Play"); empty at
  // Full, which shows nothing.
  QString indicatorText() const;

private:
  MovementLevel m_chosen = MovementLevel::Full;
  bool m_readOnly = false;
  MovementLevel m_policy = MovementLevel::Full;
};

} // namespace mitcad
