// SPDX-License-Identifier: MIT
#pragma once

// The view a 2D sketch is edited in (mitcad#5845): what the Design sketch
// editor (SketchController, its tools, SketchOverlay, the value fields)
// needs of the surface it draws on and takes the pointer from. The 3D view
// (OcctViewer) is one; a drawing sheet is the other
// (drawings/DrawingSketchEditor.hpp, SheetSketchView), where a drawing
// sketch is edited in its view's place on the sheet, at the view's scale
// and turn. Positions are the widget's logical pixels; points are of the
// sketch's plane in the design's coordinates (a drawing sketch's plane is
// its own XY plane, true size, and the sheet maps it onto the paper).

#include <functional>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QColor>
#include <QMargins>
#include <QObject>
#include <QPointF>
#include <QRect>
#include <QRectF>
#include <QSizeF>
#include <QString>
#include <QtGlobal>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "../framework/Selection.hpp"
#include "../view/ConstrainedCurveLook.hpp"
#include "../view/Navigation.hpp"
#include "../view/ProjectedCurveWidth.hpp"

class QPainter;
class QWidget;

namespace mitcad {

// What a sketch view tells the editor (OcctViewer's signals of the same
// names, relayed): the view drew a frame that may have moved the camera,
// the cards over it moved, the pointer hovers a pick of the view's own, the
// camera rests, a navigation ended, the theme or the background's tone
// changed, the bodies shown changed, Shift was pressed or let go, a frame was
// presented (mitcad#8159).
class SketchViewSignals : public QObject {
  Q_OBJECT

public:
  using QObject::QObject;

signals:
  void viewChanged();
  void coveredChanged();
  void overlayInsetsChanged();
  void hovered(const mitcad::SelectionItem& item);
  void cameraRested();
  void navigationFinished();
  void themeChanged();
  void backgroundToneChanged();
  void bodiesChanged();
  void shiftChanged(bool held);
  // A frame of the view is on the screen, as far as the view knows.
  void framePresented();
};

// A picture the view draws over what it shows (the sketch overlay): its
// painter's device in view pixels, antialiased, with the view's font. Shown,
// it is painted with the view's next frame; update() asks for one.
class SketchViewLayer {
public:
  virtual ~SketchViewLayer() = default;
  virtual void setShown(bool shown) = 0;
  virtual bool isShown() const = 0;
  virtual void update() = 0;
};

class SketchView {
public:
  virtual ~SketchView() = default;

  // --- The widget, its signals and the overlay's layer.
  virtual QWidget& viewWidget() = 0;
  virtual const QWidget& viewWidget() const = 0;
  virtual SketchViewSignals& viewSignals() = 0;
  // `paint` draws the layer; `owner` owns what the view keeps for it.
  virtual std::unique_ptr<SketchViewLayer> addSketchLayer(const QString& name, std::function<void(QPainter&)> paint,
                                                          QObject* owner) = 0;

  // --- Where things are.
  // A point of the design in the widget (continuous pixels).
  virtual QPointF toWidgetF(const gp_Pnt& point) const = 0;
  // The pointer's ray at a widget position (the view's pick convention).
  virtual std::optional<std::pair<gp_Pnt, gp_Dir>> pointerRay(const QPointF& position) const = 0;
  // The ray at a continuous widget position (the inverse of toWidgetF): its
  // origin and its direction, not of unit length.
  virtual std::optional<std::pair<gp_Pnt, gp_XYZ>> sketchRayF(const QPointF& position) const = 0;
  // The pointer's place on the sketch plane (setSketchPlane), in the
  // plane's coordinates; none when the view looks along the plane.
  virtual std::optional<gp_Pnt2d> sketchPlanePoint(const QPointF& position) const = 0;
  virtual void setSketchPlane(const gp_Ax3& plane) = 0;
  // What the places of the view depend on, as text: equal for the same
  // camera (a cache's key).
  virtual QString sketchCameraKey() const = 0;
  // Whether a point is in sight (no body in front of it).
  virtual bool inSight(const gp_Pnt& point) const = 0;
  virtual bool isNavigating() const = 0;
  // How many times the camera changed (logs of the view's places).
  virtual quint64 cameraChanges() const = 0;
  virtual bool isPerspective() const = 0;
  // What the view shows across, in mm of the design.
  virtual QSizeF visibleSize() const = 0;
  // The camera at rest (a glide ended where it goes).
  virtual void settleCamera() = 0;
  // Moves what is shown so that a point moved by `move` keeps its place
  // on the screen (a sketch scaled by its first dimension, mitcad#1948).
  virtual void shiftView(const gp_Vec& move) = 0;
  // Turns the view to look at the sketch plane square on.
  virtual void lookAtSketch() = 0;
  // Input while the view glides into the sketch ends the glide first.
  virtual void endSketchGlideForInput() = 0;
  // Brings sketch points chosen elsewhere (a Browser row) into sight,
  // fitted to them with `fit`; answers how the view moved ("pan", "fit",
  // "none"), as revealInView does.
  virtual QString revealSketchPoints(const std::vector<gp_Pnt>& points, bool fit) = 0;

  // --- What the view shows of the sketch being edited.
  virtual void setSketchThrough(const QString& sketch) = 0;
  virtual void setSketchEditing(bool editing) = 0;
  virtual void setGridOnCurvedFace(bool curved) = 0;
  virtual void setSketchInput(bool enabled, const QString& toolIcon = QString(), bool construction = false) = 0;
  virtual void setSketchHintKeyNavigation(bool on) = 0;
  virtual void setSketchConstruction(bool construction) = 0;
  virtual void setSketchSnapping(bool snapping) = 0;
  virtual void setSketchPointsHidden(bool hidden) = 0;
  virtual bool sketchPointsHidden() const = 0;
  virtual void setSketchCentresShown(bool shown) = 0;
  virtual bool sketchCentresShown() const = 0;
  virtual void setPickFilter(SelectFilter filter, std::function<bool(const SelectionItem&)> test = {}) = 0;
  // The grid's step shown (mm).
  virtual double gridStep() const = 0;

  // --- The pointer and the view's own picks.
  virtual NavigationAction pointerMoveAction() const = 0;
  // Whether the view itself picks a click there (a text, a body edge).
  virtual bool claimsClick(const QPointF& position) = 0;
  virtual bool isOnOrientationCube(const QPointF& position) = 0;
  virtual bool cubeInteraction() const = 0;
  virtual void cancelPointerInteraction() = 0;
  // Whether something else has the view's pointer and keys now, and the
  // editor leaves it every event (mitcad#6816: a tool of the drawing's own
  // on the sheet). Never in the 3D view.
  virtual bool inputTaken() const { return false; }
  // A pick of the pick list, as a click on it would pick it.
  virtual void clickItem(const SelectionItem& item, const QPointF& position, Qt::KeyboardModifiers modifiers) = 0;

  // --- What covers the view, and its look.
  virtual QMargins overlayInsets() const = 0;
  virtual std::vector<QRect> coveredRects() const = 0;
  virtual QRectF uncoveredArea() const = 0;
  // The bottom of the rows of cards at the view's top (0: none).
  virtual int topCardsBottom() const { return 0; }
  virtual void setBadgeWidth(int width) = 0;
  virtual void setBadgeArea(const QRect& area) = 0;
  virtual bool backgroundDark() const = 0;
  virtual QColor sketchHaloColor() const = 0;
  virtual ProjectedLineWidth projectedLineWidth() const = 0;
  virtual const ConstrainedCurveLook& constrainedCurveLook() const = 0;
  virtual double sketchDashPeriod() const = 0;
  virtual bool sketchBadgesAtArrow() const = 0;
  virtual const QString& sketchToolIcon() const = 0;
  virtual bool sketchConstructionBadge() const = 0;

  // --- What the view leaves out (mitcad#6318): the parts a drawing view's
  // breaks take out of it. toWidgetF squeezes them into the gap left; the
  // editor neither draws nor hits what lies there. The 3D view leaves
  // nothing out.
  virtual bool leavesPartsOut() const { return false; }
  // Whether a point of the sketch's plane lies in such a part.
  virtual bool leavesOut(const gp_Pnt& /*point*/) const { return false; }
  // The parts of the straight piece between two points that are shown:
  // where each starts and ends, 0 to 1 along it, in order.
  virtual std::vector<std::pair<double, double>> shownParts(const gp_Pnt& /*from*/, const gp_Pnt& /*to*/) const {
    return {{0.0, 1.0}};
  }
  // How far a step on the sketch's plane goes in the widget, wherever it is
  // taken: on one side of what is left out.
  virtual QPointF stepOnWidget(const gp_Vec& step) const {
    return toWidgetF(gp_Pnt(0.0, 0.0, 0.0).Translated(step)) - toWidgetF(gp_Pnt(0.0, 0.0, 0.0));
  }

  // Whether the view still is (mitcad#5845): the token expires as the
  // view's sketch view part is destroyed. OcctViewer's widget part outlives
  // it, and its destructor still sends events (a synthetic Enter or Leave)
  // through the editor's event filters, which then ask nothing of the view.
  std::weak_ptr<const bool> lifeToken() const { return m_life; }

protected:
  SketchView() = default;
  SketchView(const SketchView&) = delete;
  SketchView& operator=(const SketchView&) = delete;

private:
  std::shared_ptr<const bool> m_life = std::make_shared<const bool>(true);
};

} // namespace mitcad
