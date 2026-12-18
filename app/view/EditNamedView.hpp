// SPDX-License-Identifier: MIT
#pragma once

// Edit Named View… (mitcad#5476, app/COMMANDS.md "Edit Named View: Pitch,
// Yaw and Roll"): a named view's orientation as Pitch, Yaw and Roll in
// degrees (view/ViewAngles.hpp), opened from the view's Browser row. The
// 3D view previews the view as the values change; OK changes the named
// view with `add_named_view` and `replace` (one undo step, "Change Named
// View <name>"), its target, distance, height and projection kept; Cancel
// puts the view back as it was before the panel opened.

#include <QString>

#include "../framework/Command.hpp"

namespace mitcad {

class OcctViewer;

// "view.edit_named_view".
QString editNamedViewCommandId();

// The command's panel. It edits the entry of the `named_views` query that
// MainWindow::editNamedView gives it (CommandDef::load); `viewer` shows
// the preview.
CommandDef editNamedViewCommand(OcctViewer& viewer);

} // namespace mitcad
