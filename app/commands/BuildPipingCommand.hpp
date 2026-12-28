// SPDX-License-Identifier: MIT
#pragma once

// Piping (mitcad#7161; app/command-notes/piping.md): the Build tab's command
// that joins library components end by end, by material, joint and shape, the
// size by the clicked end; and the same panel for a placed one
// (`build.piping_edit`, opened by a double-click on it or Edit in its menu).
// The model's side is `build_piping` and its queries (reference/build.md,
// "Piping"). Registered by registerBuildCommands; PipingLibraries says
// whether it is offered.

#include <functional>

#include <QImage>
#include <QString>
#include <QVector>

#include "../build/BuildCatalog.hpp"
#include "../framework/Command.hpp"

class QWidget;

namespace mitcad {

class CloudCommunity;
class CommandRegistry;
class DocumentHost;

inline constexpr const char* kPipingEditCommand = "build.piping_edit";

// What the panel takes from the window it is in.
struct PipingHooks {
  QWidget* window = nullptr;
  // Opens the component picker on these for the command's input `component`,
  // `current` the one chosen (its key).
  std::function<void(const QString& command, const QVector<build::Part>& parts, const QString& current)> ask;
  // The command ended: a picker open for it closes.
  std::function<void(const QString& command)> ended;
  std::function<QImage(const build::Part&)> thumbnail;
  // The window's MitCad Cloud, for a component whose library is not on this
  // computer yet; none: such a one is refused.
  std::function<CloudCommunity*()> community;
};

void registerPipingCommands(CommandRegistry& registry, DocumentHost& host, const PipingHooks& hooks);

// The placed piping component at an occurrence path from the root that the
// panel can edit: directly in the active component. Its path from there;
// empty for any other.
QString pipingPartAt(const QString& occurrence, const CommandContext& context);

} // namespace mitcad
