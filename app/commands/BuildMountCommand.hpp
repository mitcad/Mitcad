// SPDX-License-Identifier: MIT
#pragma once

// Mount Component (mitcad#4345): the Build tab's CONNECT command that puts
// any component on a profile's side by its mount face and holes, cuts its
// holes into the profile and optionally puts screws in them
// (app/COMMANDS.md, "Mount Component"). Registered after Swap Fasteners
// by registerBuildCommands.

#include <QJsonObject>
#include <QString>

#include "../framework/Command.hpp"

namespace mitcad {

class DocumentHost;

CommandDef buildMountCommand(DocumentHost& host, const CommandContext& context);

// A Replace Component kept as a preview until its replacement has its mount
// setup (mitcad#4374): the dialog's command checkpoint, its
// `replace_component` command, the replacement's uid and name.
struct PendingMountReplace {
  QString token;
  QJsonObject command;
  QString component;
  QString name;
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
