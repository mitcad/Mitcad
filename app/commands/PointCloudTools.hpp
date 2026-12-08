// SPDX-License-Identifier: MIT
#pragma once

// Point cloud tools (mitcad#2516; app/COMMANDS.md "Point Cloud Tools"):
// Align Point Cloud, Filter Point Cloud and Reconstruct Mesh, registered
// by MainWindow::registerPointCloudCommands after Move Point Cloud; and
// Extract Contours and Terrain Volume of a survey's ground (mitcad#3363,
// app/COMMANDS.md "Survey Point Clouds"); and Point Cloud Display
// (mitcad#3533).

#include <functional>

#include <QColor>
#include <QString>

#include "../framework/Command.hpp"
#include "../view/PointCloudDisplay.hpp"

namespace mitcad {

class DocumentHost;

// The cloud a tool's panel starts with, taken once: the one whose Browser
// row opened it (empty: the design's first cloud).
using ChosenCloud = std::function<QString()>;

CommandDef pointCloudAlignCommand(DocumentHost& host, ChosenCloud chosen);
CommandDef pointCloudFilterCommand(ChosenCloud chosen);
CommandDef pointCloudReconstructCommand(ChosenCloud chosen);
CommandDef pointCloudContoursCommand(ChosenCloud chosen);
CommandDef pointCloudTerrainVolumeCommand(ChosenCloud chosen);

// Point Cloud Display (mitcad#3533, app/COMMANDS.md "Point Cloud Display"):
// what its panel asks of the window, which keeps each cloud's display for
// its session (MainWindowPointCloudDisplay.cpp).
struct PointCloudDisplayLink {
  // The cloud's display now (the defaults when it has none).
  std::function<PointCloudDisplay(const QString& cloud)> current;
  // The panel's settings shown on the cloud while the panel is open, and
  // what the view then shows of it.
  std::function<PointCloudDisplayShown(const QString& cloud, const PointCloudDisplay& display)> show;
  // The panel closed: OK keeps what it showed for the session, Cancel
  // puts back what was before.
  std::function<void(bool kept)> ended;
  // Choose Color…: the color dialog from `initial`, its color into the
  // panel's Color.
  std::function<void(const QColor& initial)> chooseColor;
};
// The panel: point size, colors, opacity and one clip at a time (a box, a
// plane's slab, or the open 2D sketch's plane), turned on or off. It
// changes nothing in the design and opens in a 2D sketch too.
CommandDef pointCloudDisplayCommand(PointCloudDisplayLink link, ChosenCloud chosen);

} // namespace mitcad
