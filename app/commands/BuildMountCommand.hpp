// SPDX-License-Identifier: MIT
#pragma once

// Mount Component (mitcad#4345): the Build tab's PLACE command that puts
// any component on a profile's side by its mount face and holes, cuts its
// holes into the profile and optionally puts screws in them
// (app/COMMANDS.md, "Mount Component"). Registered after Swap Fasteners
// by registerBuildCommands.

#include <functional>

#include <QImage>
#include <QJsonObject>
#include <QString>
#include <QVector>

#include "../build/BuildCatalog.hpp"
#include "../framework/Command.hpp"

namespace mitcad {

class DocumentHost;

// The component picker for Mount Component's Screw (mitcad#4533), as the
// Build commands open it: `ask` shows `parts` with `current` chosen, the
// choice going into the input `screw`; `thumbnail` is the library's picture
// of a part; `close` closes the picker opened by `ask`, also a pinned one,
// when Screw is hidden (mitcad#8193). Each may be empty (no picker, no
// picture).
struct MountScrewPicker {
  std::function<void(const QVector<build::Part>& parts, const QString& current)> ask;
  std::function<QImage(const build::Part&)> thumbnail;
  std::function<void()> close;
};

CommandDef buildMountCommand(DocumentHost& host, const CommandContext& context,
                             MountScrewPicker screwPicker = MountScrewPicker());

// The feature to edit a mount by (mitcad#4533): the joint of the mount
// whose component, or a screw, washer or nut it added, an item of the view
// lies in; empty for an item of no mounted component. A double-click on a
// mounted component opens Mount Component with that mount (the panel is
// the editor of the features a mount made, CommandDef::editsMade).
QString mountFeatureOfItem(const SelectionItem& item, const CommandContext& context);

// A Replace Component kept as a preview until its replacement has its mount
// setup (mitcad#4374): the dialog's command checkpoint, its
// `replace_component` command, the replacement's uid and name.
struct PendingMountReplace {
  QString token;
  QJsonObject command;
  QString component;
  QString name;
  // The occurrence replaced, its path from the root (mitcad#7326): the view
  // goes to it while its mount face is asked for.
  QString occurrence;
};

// Hands a pending replace to Mount Setup (build.mount_setup), which the
// caller starts next.
void setPendingMountReplace(const PendingMountReplace& pending);

// Mount Setup (mitcad#4374): the replacement's mount face and holes picked
// on the preview Replace Component keeps; OK takes the preview back and
// replaces again with the picks (`mount_setup`, one undo step), Cancel takes
// it back and keeps the old component. Not on a toolbar: Replace Component
// opens it.
CommandDef buildMountSetupCommand(DocumentHost& host, const CommandContext& context);

} // namespace mitcad
