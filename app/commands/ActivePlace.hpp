// SPDX-License-Identifier: MIT
#pragma once

// Where the commands that place library components put them: the active
// component, and a pick's path from it (Place Component, mitcad#525; Piping,
// mitcad#7161), as `mount.at` of insert_component and `at` of build_piping
// take it (reference/linked-designs.md, "Mount frames").

#include <optional>

#include <QString>

#include <gp_Trsf.hxx>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

// The active component: where insert_component puts a component. Its path
// from the root ("" for the root), its placement in the design and name.
struct Active {
  QString component;
  QString path;
  gp_Trsf world;
  QString name;
};

Active activeOf(const CommandContext& context);

// A path from the root as one from the active component; none when it does
// not lead into it.
std::optional<QString> pathFromActive(const QString& path, const Active& active);
// An item's occurrence path from the active component; none when the item
// is not inside it.
std::optional<QString> pathFromActive(const SelectionItem& item, const Active& active);

} // namespace mitcad::cmd
