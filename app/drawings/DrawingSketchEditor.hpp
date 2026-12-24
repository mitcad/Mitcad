// SPDX-License-Identifier: MIT
#pragma once

// The Design sketch editor on the drawing sheet (mitcad#5845, app/COMMANDS.md
// "Drawing sketches: the Design sketch editor on the sheet"): a drawing
// sketch opened on the sheet is edited by the Design sketch editor itself
// (sketch::SketchController with its tools, snaps, value fields and
// SketchOverlay), as a design sketch is in the 3D view.
//
// SheetSketchView is the sheet as the view the editor draws on and takes
// the pointer from (SketchView): the sketch's plane is its own XY plane, true
// size, and the view's map (the `drawing_sketch` query's `map`: scale,
// anchor, place and turn) puts its points on the sheet, the sheet's pan and
// zoom on the screen. The overlay is painted over the sheet as the sheet
// paints its drafting overlays; nothing of the 3D view (no camera, cube,
// bodies or grid) is there.
//
// DrawingSketchEditor owns the sheet's view, a host of its own (the
// selection of the sketch's curves, points, constraints and dimensions on
// the sheet; everything else is the main window's) and the controller. A
// click that the controller leaves to the view picks the curve or point
// under it (or clears the selection), the pointer hovers them, Esc ends
// the tool or clears the selection, Delete deletes what is selected, Enter
// confirms; the middle button and the wheel pan and zoom the sheet.
//
// Logs "Drawing sketch editor: opened Sketch1 (view 1, scale 2, turn 30)",
// "Drawing sketch editor: closed", "Drawing sketch editor picked c3" (or
// "nothing") and "Drawing sketch editor map: scale 2, turn 30, anchor x,y,
// place x,y" when the map changes.

#include <functional>
#include <memory>
#include <vector>

#include <QJsonObject>
#include <QObject>
#include <QPointF>
#include <QPointer>
#include <QString>
#include <gp_Ax3.hxx>

#include "../sketch/SketchView.hpp"
#include "../view/ConstrainedCurveLook.hpp"
#include "SketchSheetMap.hpp"

class QEvent;
class QPainter;

namespace mitcad {
class CommandRegistry;
class SketchHost;
namespace sketch {
class SketchController;
}
} // namespace mitcad

namespace mitcad::drawings {

class DrawingSheetView;
class SheetSketchHost;
class SheetSketchLayer;

class SheetSketchView final : public QObject, public SketchView {
public:
  explicit SheetSketchView(DrawingSheetView& sheet, QObject* parent = nullptr);
  ~SheetSketchView() override;
  SheetSketchView(const SheetSketchView&) = delete;
  SheetSketchView& operator=(const SheetSketchView&) = delete;

  void setMap(const SketchSheetMap& map);
  const SketchSheetMap& map() const { return m_map; }
  // The sheet's events the editor takes after the controller (true: taken).
  void setEventHook(std::function<bool(QEvent*)> hook) { m_hook = std::move(hook); }
  // A row of the pick list chosen (clickItem).
  void setClickItem(std::function<void(const SelectionItem&, Qt::KeyboardModifiers)> click) {
    m_clickItem = std::move(click);
  }
  // Whether the paper is drawn dark (Preferences › Display, mitcad#5227).
  void setBackgroundDark(std::function<bool()> dark) { m_dark = std::move(dark); }
  // Paints the shown layers over the sheet; the sheet's paint calls it.
  // A pan or a zoom since the last paint is told as viewChanged.
  void paint(QPainter& painter);
  // Logs the map when it changed since it was last logged.
  void logMap();

  // SketchView
  QWidget& viewWidget() override;
  const QWidget& viewWidget() const override;
  SketchViewSignals& viewSignals() override { return m_signals; }
  std::unique_ptr<SketchViewLayer> addSketchLayer(const QString& name, std::function<void(QPainter&)> paint,
                                                  QObject* owner) override;
  QPointF toWidgetF(const gp_Pnt& point) const override;
  std::optional<std::pair<gp_Pnt, gp_Dir>> pointerRay(const QPointF& position) const override;
  std::optional<std::pair<gp_Pnt, gp_XYZ>> sketchRayF(const QPointF& position) const override;
  std::optional<gp_Pnt2d> sketchPlanePoint(const QPointF& position) const override;
  void setSketchPlane(const gp_Ax3& plane) override { m_plane = plane; }
  QString sketchCameraKey() const override;
  bool inSight(const gp_Pnt& /*point*/) const override { return true; }
  bool isNavigating() const override { return false; }
  quint64 cameraChanges() const override { return m_cameraChanges; }
  bool isPerspective() const override { return false; }
  QSizeF visibleSize() const override;
  void settleCamera() override {}
  void shiftView(const gp_Vec& move) override;
  void lookAtSketch() override {}
  void endSketchGlideForInput() override {}
  // The sheet is not moved to bring the points into sight.
  QString revealSketchPoints(const std::vector<gp_Pnt>& /*points*/, bool /*fit*/) override {
    return QStringLiteral("none");
  }
  void setSketchThrough(const QString& /*sketch*/) override {}
  void setSketchEditing(bool /*editing*/) override {}
  void setGridOnCurvedFace(bool /*curved*/) override {}
  void setSketchInput(bool enabled, const QString& toolIcon = QString(), bool construction = false) override;
  void setSketchHintKeyNavigation(bool /*on*/) override {}
  void setSketchConstruction(bool construction) override { m_construction = construction; }
  void setSketchSnapping(bool /*snapping*/) override {}
  void setSketchPointsHidden(bool hidden) override { m_pointsHidden = hidden; }
  bool sketchPointsHidden() const override { return m_pointsHidden; }
  void setSketchCentresShown(bool shown) override { m_centresShown = shown; }
  bool sketchCentresShown() const override { return m_centresShown; }
  void setPickFilter(SelectFilter /*filter*/, std::function<bool(const SelectionItem&)> /*test*/ = {}) override {}
  // No grid of its own: the drawing's snaps are not the sketch's.
  double gridStep() const override { return 0.0; }
  NavigationAction pointerMoveAction() const override { return NavigationAction::None; }
  bool claimsClick(const QPointF& /*position*/) override { return false; }
  bool isOnOrientationCube(const QPointF& /*position*/) override { return false; }
  bool cubeInteraction() const override { return false; }
  void cancelPointerInteraction() override {}
  void clickItem(const SelectionItem& item, const QPointF& position, Qt::KeyboardModifiers modifiers) override;
  QMargins overlayInsets() const override { return QMargins(); }
  std::vector<QRect> coveredRects() const override { return {}; }
  QRectF uncoveredArea() const override;
  void setBadgeWidth(int /*width*/) override {}
  void setBadgeArea(const QRect& /*area*/) override {}
  bool backgroundDark() const override { return m_dark && m_dark(); }
  QColor sketchHaloColor() const override;
  ProjectedLineWidth projectedLineWidth() const override { return m_projectedWidth; }
  const ConstrainedCurveLook& constrainedCurveLook() const override { return m_constrainedLook; }
  double sketchDashPeriod() const override;
  bool sketchBadgesAtArrow() const override { return m_input; }
  const QString& sketchToolIcon() const override { return m_toolIcon; }
  bool sketchConstructionBadge() const override { return m_input && m_construction; }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  friend class SheetSketchLayer;
  // A point of the design in the sketch plane's coordinates, and back.
  QPointF inPlane(const gp_Pnt& point) const;
  gp_Pnt onPlane(const QPointF& sketch) const;
  // The pixels per sketch millimetre.
  double pixelsPerMillimetre() const;
  QString transformKey() const;

  DrawingSheetView& m_sheet;
  SketchViewSignals m_signals;
  SketchSheetMap m_map;
  QString m_loggedMap;
  gp_Ax3 m_plane;
  std::vector<SheetSketchLayer*> m_layers;
  std::function<bool(QEvent*)> m_hook;
  std::function<void(const SelectionItem&, Qt::KeyboardModifiers)> m_clickItem;
  std::function<bool()> m_dark;
  QString m_paintedKey;
  quint64 m_cameraChanges = 0;
  QString m_toolIcon;
  bool m_input = false;
  bool m_construction = false;
  bool m_pointsHidden = false;
  bool m_centresShown = true;
  ProjectedLineWidth m_projectedWidth = ProjectedLineWidth::Normal;
  ConstrainedCurveLook m_constrainedLook;
};

class DrawingSketchEditor : public QObject {
public:
  // `window`: the main window's sketch host (the model, messages,
  // commands); `registry`: the window's commands, which the Sketch
  // toolbar and the Sketch Palette run. A child of the sheet.
  DrawingSketchEditor(DrawingSheetView& sheet, SketchHost& window, CommandRegistry& registry);
  ~DrawingSketchEditor() override;
  DrawingSketchEditor(const DrawingSketchEditor&) = delete;
  DrawingSketchEditor& operator=(const DrawingSketchEditor&) = delete;

  // Opens the drawing sketch `sketch` of view `view` in `drawing` (its uid,
  // D1) in the editor; closes the one open first.
  void open(const QString& drawing, int view, int sketch);
  // Ends the edit: the tool stops, nothing pending is committed.
  void close();
  bool isActive() const;
  sketch::SketchController& controller() { return *m_controller; }
  SheetSketchView& view() { return *m_view; }
  // The model changed: the view's map and the sketch read again.
  void reload();
  // Paints the editor's overlay over the sheet (the sheet's paint).
  void paint(QPainter& painter);

private:
  // The sheet's events the controller left (SheetSketchView::setEventHook).
  bool sheetEvent(QEvent* event);
  // What a click at `position` selects: the curve or point there.
  SelectionItem itemAt(const QPointF& position) const;
  void hoverAt(const QPointF& position);
  void clickAt(const QPointF& position, Qt::KeyboardModifiers modifiers);
  void readMap();

  DrawingSheetView& m_sheet;
  SketchHost& m_window;
  SheetSketchView* m_view = nullptr;
  std::unique_ptr<SheetSketchHost> m_host;
  sketch::SketchController* m_controller = nullptr;
  QJsonObject m_address;
  QString m_hovered;
  bool m_pressed = false;
  bool m_pressMoved = false;
  QPointF m_pressAt;
};

} // namespace mitcad::drawings
