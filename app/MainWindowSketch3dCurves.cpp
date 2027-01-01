// SPDX-License-Identifier: MIT
// The 3D Curves menus of Solid › Create › Curves and Surface › Curves
// (mitcad#7918, app/command-notes/3d-curves-menus.md): the curve to draw is
// chosen first. Each entry starts Create 3D Sketch's own path (startSketch,
// createSpatialSketch) on the plane or planar face selected, or asks for
// one, and then the sketch tool of its name (trigger, Sketch3dController::
// toolForCommand), which takes the first point at once. Line asks for no
// plane (mitcad#8106): its sketch has the active component's XY frame, for
// coordinates only.

#include "MainWindow.hpp"

#include <algorithm>
#include <array>
#include <utility>

#include <QCoreApplication>
#include <QtLogging>

#include "framework/CommandRegistry.hpp"
#include "framework/RibbonLabels.hpp"
#include "sketch/Sketch3dController.hpp"

namespace mitcad {
namespace {

// An entry of the menus: its id, the sketch tool it starts, whose name and
// icon it has, and its tooltip.
struct SketchCurve {
  const char* id;
  const char* tool;
  const char* tooltip;
  bool needsPlane = true;
};

constexpr std::array<SketchCurve, 6> kSketchCurves{{
    {"sketch.line_3d", "sketch.line",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws a line between any two points in space, in a new 3D sketch"), false},
    {"sketch.arc_3d", "sketch.arc",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws arcs through three points in a new 3D sketch")},
    {"sketch.arc_center_3d", "sketch.arc_center",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws arcs around a center in a new 3D sketch")},
    {"sketch.arc_tangent_3d", "sketch.arc_tangent",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws a line and arcs that leave it smoothly in a new 3D sketch")},
    {"sketch.spline_3d", "sketch.spline",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws a smooth curve through points in a new 3D sketch")},
    {"sketch.spline_control_3d", "sketch.spline_control",
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Draws a smooth curve shaped by control points in a new 3D sketch")},
}};

} // namespace

void MainWindow::registerSketchCurveCommands() {
  for (const SketchCurve& curve : kSketchCurves) {
    const QString id = QString::fromLatin1(curve.id);
    const CommandDef* tool = m_registry->find(QString::fromLatin1(curve.tool));
    if (tool == nullptr) {
      qCritical().noquote() << QStringLiteral("3D Curves: no sketch tool for %1").arg(id);
      continue;
    }
    CommandDef def;
    def.id = id;
    def.name = tool->name;
    def.icon = tool->icon;
    def.shortLabel = tool->shortLabel.isEmpty() ? defaultShortLabel(tool->id) : tool->shortLabel;
    def.tooltip = tr(curve.tooltip);
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Model;
    def.startsSketchTool = tool->id;
    def.keywords = {QStringLiteral("3d curve"), QStringLiteral("3d sketch"), QStringLiteral("space curve"),
                    QStringLiteral("3d ") + tool->name.toLower()};
    def.run = [this, id] { startSketchCurve(id); };
    m_registry->add(def);
  }
}

void MainWindow::startSketchCurve(const QString& id) {
  if (m_mode != Mode::Idle) {
    return;
  }
  setSketchKind(true); // forgets a curve chosen before
  const auto curve = std::find_if(kSketchCurves.begin(), kSketchCurves.end(),
                                  [&id](const SketchCurve& c) { return id == QLatin1String(c.id); });
  if (curve != kSketchCurves.end() && !curve->needsPlane) {
    // The active component's own XY plane, no link to what is selected.
    if (sketchMayStart()) {
      m_sketchCurve = id;
      createSpatialSketch({{QStringLiteral("plane"), QStringLiteral("xy")}});
      drawSketchCurve();
      m_sketchCurve.clear(); // refused: nothing waits
    }
    return;
  }
  m_sketchCurve = id;
  startSketch();
  if (m_mode != Mode::PickPlane) {
    m_sketchCurve.clear(); // drawn on the selection, or refused
    return;
  }
  qDebug().noquote() << QStringLiteral("3D Curves: %1 waits for its plane").arg(id);
}

void MainWindow::drawSketchCurve() {
  if (m_mode != Mode::Sketch || m_sketchCurve.isEmpty()) {
    return; // no sketch was made: another plane can be picked for the curve
  }
  m_openSketchCurve = std::exchange(m_sketchCurve, QString());
  const CommandDef* def = m_registry->find(m_openSketchCurve);
  if (def == nullptr || m_sketch3d == nullptr || !m_sketch3d->isActive()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("3D Curves: %1 starts %2").arg(def->id, def->startsSketchTool);
  trigger(def->startsSketchTool);
}

QString MainWindow::sketchCurveName() const {
  const CommandDef* def = m_sketchCurve.isEmpty() ? nullptr : m_registry->find(m_sketchCurve);
  return def != nullptr ? def->name : QString();
}

bool MainWindow::leaveUndrawnSketchCurve() {
  if (m_openSketchCurve.isEmpty() || m_mode != Mode::Sketch || m_sketch3d == nullptr || !m_sketch3d->isActive() ||
      m_sketch3d->toolActive() || !editingSketchEmpty() || documentRevision() != m_sketchEnterRevision) {
    return false;
  }
  const CommandDef* def = m_registry->find(m_openSketchCurve);
  const QString id = m_openSketchCurve;
  escapeSketch(); // the new empty sketch is taken back, no undo step left
  if (m_mode != Mode::Sketch) {
    showHint(tr("%1 canceled; nothing was drawn.").arg(def != nullptr ? def->name : tr("3D Sketch")));
    qDebug().noquote() << QStringLiteral("3D Curves: %1 cancelled before drawing").arg(id);
  }
  return true;
}

} // namespace mitcad
