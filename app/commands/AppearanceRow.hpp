// SPDX-License-Identifier: MIT
#pragma once

// The Appearance tool's appearance row for another command's panel
// (mitcad#6169, Print Appearance; MaterialCommands.cpp): the tile with the
// swatch and the name, its picker of the design's and the library's
// appearances with Recent and Edit Appearances…, and what the picks have.

#include <functional>

#include <QString>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

struct AppearanceRow {
  // The choice input, by the id given: the chosen appearance's id, empty
  // while the picks have several, defaultAppearanceKey() while they have
  // none of their own. The picker does not offer the last.
  InputDef input;
  // Reads the appearances and the bodies again: as the panel opens and
  // when they changed beside it.
  std::function<void(const CommandContext&)> read;
  // What the picked bodies and faces have, as the input's value.
  std::function<QString(const Selection& bodies, const Selection& faces)> shared;
};

// `command` is the id of the command the row is in, `input` the row's own,
// `log` the name its picker's log lines have. `defaultName` names the
// appearance that shows on picks without one of their own (empty: not
// known). The picker lists the appearances of the material's class of the
// panel's inputs `bodies` and `faces` first.
AppearanceRow appearanceRow(const QString& command, const QString& input, const QString& log,
                            std::function<QString()> defaultName);
// The row's value for picks without an appearance of their own.
QString defaultAppearanceKey();

} // namespace mitcad::cmd
