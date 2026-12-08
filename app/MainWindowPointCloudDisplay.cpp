// SPDX-License-Identifier: MIT
// Point Cloud Display (mitcad#3533, app/COMMANDS.md "Point Cloud Display";
// view/PointCloudDisplay.hpp): how the view draws each point cloud for this
// window's session, never written to the design. The panel
// (commands/PointCloudTools.cpp) opens from a cloud's Browser row, also in
// a 2D sketch, which stays open; while it is open its settings are shown
// on its cloud, OK keeps them and Cancel puts back what was. A clip keeps
// the points inside a box, within a slab about a picked plane, or within a
// distance of the open 2D sketch's plane where the view shows the sketch
// (its occurrence's placement included); the sketch's clip waits while no
// 2D sketch is open. The Browser row turns a given clip off and on again.
// The cloud's points, transform and file data are never changed and no
// other cloud is made: the clip only picks which of the points the view
// draws (MainWindow::drawPointClouds), and a shown Point Cloud Deviation's
// measured points are clipped alike, in their colors.
#include "MainWindow.hpp"

#include <cstddef>
#include <optional>
#include <utility>

#include <QColor>
#include <QtLogging>

#include "commands/PrintAnalysis.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/Dialogs.hpp"
#include "framework/Theme.hpp"
#include "sketch/Sketch3dController.hpp"

namespace mitcad {
namespace {

const QString kDisplayId = QStringLiteral("view.point_cloud_display");

// Whether the clip has what it clips to (the sketch's always: it waits).
bool clipGiven(const PointCloudClip& clip) {
  switch (clip.source) {
  case PointCloudClip::Source::Box:
    return clip.boxSet;
  case PointCloudClip::Source::Plane:
    return clip.planeSet;
  case PointCloudClip::Source::Sketch:
    break;
  }
  return true;
}

bool clipsAtSketch(const PointCloudDisplay& display) {
  return display.clip.on && display.clip.source == PointCloudClip::Source::Sketch;
}

} // namespace

PointCloudDisplay MainWindow::pointCloudDisplayOf(const QString& name) const {
  if (m_pointCloudDisplayPanel && m_pointCloudDisplayPanel->first == name) {
    return m_pointCloudDisplayPanel->second;
  }
  return m_pointCloudDisplays.value(name);
}

std::optional<ClipPlane> MainWindow::pointCloudSketchPlane() const {
  // The 2D sketch edited, also while one of its tools' panels is open; its
  // model's frame is placed where the view shows its component.
  if (!sketchShown() || (m_sketch3d != nullptr && m_sketch3d->isActive())) {
    return std::nullopt;
  }
  const geometry::Frame& frame = m_sketch->model().frame;
  const gp_Dir normal = frame.normal();
  ClipPlane plane;
  plane.origin = {{frame.origin.X(), frame.origin.Y(), frame.origin.Z()}};
  plane.normal = {{normal.X(), normal.Y(), normal.Z()}};
  return plane;
}

std::optional<PointCloudDrawn> MainWindow::displayedPointCloud(const QString& name) const {
  const auto found = m_pointCloudPoints.constFind(name);
  if (found == m_pointCloudPoints.cend()) {
    return std::nullopt;
  }
  const PointCloudDisplay display = pointCloudDisplayOf(name);
  const std::optional<ClipRegion> region = clipRegionOf(display.clip, pointCloudSketchPlane());
  PointCloudDrawn cloud;
  if (name == m_deviationSample.cloud) {
    // The deviation draws the points it measured; the rest dimmed, so the
    // whole cloud stays in sight (mitcad#2265): picked of the whole cloud
    // (the deviation's sample counts its points), then clipped.
    cloud = unmeasuredPoints(found.value(), m_deviationSample);
    if (region) {
      cloud = clippedCloud(cloud, *region);
    }
  } else {
    cloud = region ? clippedCloud(found.value(), *region) : found.value();
  }
  applyLook(cloud, display.look);
  return cloud;
}

void MainWindow::redrawPointCloudDisplays() {
  drawPointClouds();
  if (!m_deviationSample.cloud.isEmpty()) {
    showPrintOverlay(m_printOverlayComputed);
  }
}

void MainWindow::clipDeviationOverlay(const QString& cloud, PrintOverlay& drawn) const {
  if (cloud.isEmpty() || drawn.cloudPoints.empty()) {
    return;
  }
  const std::optional<ClipRegion> region = clipRegionOf(pointCloudDisplayOf(cloud).clip, pointCloudSketchPlane());
  if (region) {
    clipDeviationPoints(drawn.cloudPoints, drawn.cloudColors, drawn.cloudDistances, *region);
  }
}

void MainWindow::followPointCloudSketchPlane() {
  const std::optional<ClipPlane> plane = pointCloudSketchPlane();
  const QString key = plane ? QStringLiteral("%1 %2 %3 %4 %5 %6")
                                  .arg(plane->origin[0])
                                  .arg(plane->origin[1])
                                  .arg(plane->origin[2])
                                  .arg(plane->normal[0])
                                  .arg(plane->normal[1])
                                  .arg(plane->normal[2])
                            : QString();
  if (key == m_pointCloudSketchKey) {
    return;
  }
  m_pointCloudSketchKey = key;
  bool clipped = m_pointCloudDisplayPanel && clipsAtSketch(m_pointCloudDisplayPanel->second);
  for (auto it = m_pointCloudDisplays.cbegin(); it != m_pointCloudDisplays.cend() && !clipped; ++it) {
    clipped = clipsAtSketch(it.value());
  }
  if (!clipped) {
    return;
  }
  // For UI tests: the sketch-plane clip follows the sketch.
  qDebug().noquote() << (plane ? QStringLiteral("Point clouds clipped at the sketch plane")
                               : QStringLiteral("Point clouds wait for a sketch plane"));
  redrawPointCloudDisplays();
}

PointCloudDisplayLink MainWindow::pointCloudDisplayLink() {
  PointCloudDisplayLink link;
  link.current = [this](const QString& cloud) {
    PointCloudDisplay display = m_pointCloudDisplays.value(cloud);
    // Custom Color starts at a view color, readable on the view's
    // background.
    if (!display.look.custom.isValid()) {
      display.look.custom = viewColor(ColorRole::PreviewTarget, m_viewer->backgroundDark());
    }
    return display;
  };
  // Called by the panel's inspection, on the UI thread (the asynchronous
  // inspections are the macOS native frontend's, not built).
  link.show = [this](const QString& cloud, const PointCloudDisplay& display) {
    m_pointCloudDisplayPanel = std::make_pair(cloud, display);
    redrawPointCloudDisplays();
    PointCloudDisplayShown shown;
    const auto found = m_pointCloudPoints.constFind(cloud);
    shown.drawn = found != m_pointCloudPoints.cend() && shownPointClouds(m_snapshot.pointClouds).contains(cloud);
    if (!shown.drawn) {
      return shown;
    }
    const std::optional<ClipPlane> sketch = pointCloudSketchPlane();
    const std::optional<ClipRegion> region = clipRegionOf(display.clip, sketch);
    shown.total = found.value().count();
    shown.shown = region ? clippedCloud(found.value(), *region).count() : shown.total;
    shown.waitsForSketch = waitsForSketch(display.clip, sketch);
    return shown;
  };
  link.ended = [this](bool kept) {
    if (!m_pointCloudDisplayPanel) {
      return;
    }
    if (kept) {
      m_pointCloudDisplays.insert(m_pointCloudDisplayPanel->first, m_pointCloudDisplayPanel->second);
      // For UI tests: what the session keeps.
      qDebug().noquote() << QStringLiteral("Point cloud display kept: %1: %2")
                                .arg(m_pointCloudDisplayPanel->first,
                                     pointCloudDisplayLog(m_pointCloudDisplayPanel->second));
    }
    m_pointCloudDisplayPanel.reset();
    redrawPointCloudDisplays();
  };
  link.chooseColor = [this](const QColor& initial) {
    const QColor start = initial.isValid() ? initial : viewColor(ColorRole::PreviewTarget, m_viewer->backgroundDark());
    const QColor color = dialogColor(start, this, tr("Point Cloud Color"));
    if (color.isValid()) {
      chooseInCommand(kDisplayId, QStringLiteral("color"), color.name(QColor::HexRgb).toUpper());
    }
  };
  return link;
}

void MainWindow::editPointCloudDisplay(const QString& name) {
  // From the model or a 2D sketch, which stays open; not over another
  // panel, nor in a 3D sketch.
  if ((m_mode != Mode::Idle && m_mode != Mode::Sketch) || (m_sketch3d != nullptr && m_sketch3d->isActive())) {
    return;
  }
  const CommandDef* def = m_registry->find(kDisplayId);
  if (def == nullptr) {
    return;
  }
  m_pointCloudForTool = name;
  startFeatureCommand(*def);
  m_pointCloudForTool.clear();
}

std::optional<bool> MainWindow::pointCloudClipping(const QString& name) const {
  // None while its panel is open (the panel's Clip Points turns it), or
  // until a clip is given.
  if (m_pointCloudDisplayPanel) {
    return std::nullopt;
  }
  const auto found = m_pointCloudDisplays.constFind(name);
  if (found == m_pointCloudDisplays.cend() || !clipGiven(found.value().clip)) {
    return std::nullopt;
  }
  return found.value().clip.on;
}

void MainWindow::setPointCloudClipping(const QString& name, bool on) {
  const auto found = m_pointCloudDisplays.find(name);
  if (found == m_pointCloudDisplays.end() || m_pointCloudDisplayPanel) {
    return;
  }
  found.value().clip.on = on;
  // For UI tests: the clip turned, the cloud's points as they were.
  qDebug().noquote() << QStringLiteral("Point cloud %1 clip %2")
                            .arg(name, on ? QStringLiteral("on") : QStringLiteral("off"));
  redrawPointCloudDisplays();
}

} // namespace mitcad
