// SPDX-License-Identifier: MIT
// How the design's origin and construction geometry are drawn (mitcad#1748,
// GitHub mitcad/Mitcad#273 and #279; app/COMMANDS.md "Origin planes and
// the size of construction geometry"): Preferences › Display › Origin
// planes (view/OriginPreference.hpp) given to the view, and the resize
// handles of a selected construction plane or axis (view/DatumHandles.hpp),
// whose drag sets the size the model keeps with the feature
// (set_datum_display_size). And the normal of a selected or hovered
// construction plane (mitcad#6564, view/PlaneNormalMarkers.hpp).
#include "MainWindow.hpp"

#include <algorithm>
#include <exception>
#include <optional>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QTimer>
#include <QtLogging>

#include <AIS_AnimationCamera.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <Bnd_Box.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>

#include "OcctViewer.hpp"
#include "browser/BrowserController.hpp"
#include "framework/Command.hpp"
#include "framework/ModelShapes.hpp"
#include "view/DatumHandles.hpp"
#include "view/OriginPreference.hpp"
#include "view/PlaneNormalMarkers.hpp"

namespace mitcad {

void MainWindow::applyOriginDisplay(bool redraw) {
  if (redraw && modelBusy()) {
    // The datums are read from the model: once its job is done.
    QTimer::singleShot(200, this, [this] { applyOriginDisplay(true); });
    return;
  }
  m_originDisplay = savedOriginDisplay();
  const bool onScreen = m_originDisplay.size == OriginSize::Screen;
  const bool corner = m_originDisplay.style == OriginStyle::Corner;
  m_viewer->setOriginLook(onScreen, corner);
  // What a fit frames with nothing else shown and a new design's first view
  // (mitcad#1000): the planes' box as they are drawn in millimetres; with
  // Size Screen they have no size in the model, and the 100 mm centred box
  // keeps a new design's scale as it was.
  Bnd_Box box;
  const double side = onScreen ? kDefaultDatumSize : m_originDisplay.millimetres;
  if (corner && !onScreen) {
    box.Update(0.0, 0.0, 0.0, side, side, side);
  } else {
    box.Update(-side / 2.0, -side / 2.0, -side / 2.0, side / 2.0, side / 2.0, side / 2.0);
  }
  m_viewer->setOriginBox(box);
  qDebug().noquote() << QStringLiteral("Origin planes: %1").arg(m_originDisplay.describe());
  if (!redraw) {
    return;
  }
  showDatums();
  if (m_mode == Mode::Idle) {
    updateIdleHighlights(); // a selected origin plane's highlight as it is drawn now
  }
}

double MainWindow::originDrawnSize() const {
  return m_originDisplay.size == OriginSize::Screen ? kOriginScreenPixels * m_viewer->devicePixelRatioF()
                                                    : m_originDisplay.millimetres;
}

Bnd_Box MainWindow::originPlanesBox() const {
  const double side = originModelSize(originPlace());
  Bnd_Box box;
  if (m_originDisplay.style == OriginStyle::Corner) {
    box.Update(0.0, 0.0, 0.0, side, side, side);
  } else {
    box.Update(-side / 2.0, -side / 2.0, -side / 2.0, side / 2.0, side / 2.0, side / 2.0);
  }
  // The active component's origin where its occurrence places it
  // (mitcad#3322).
  const QString occurrence = originOccurrence();
  return occurrence.isEmpty() ? box : box.Transformed(placementOf(occurrence).Transformation());
}

void MainWindow::keepOriginClearOfCards() {
  // Only the Floating layout's cards float over the view; Docked panels are
  // beside it.
  if (m_floating == nullptr || !m_originClearArmed || m_mode != Mode::PickPlane) {
    return;
  }
  // The planes' size on the screen where the view is going (a new design's
  // framing made first).
  m_viewer->settleCamera();
  if (m_viewer->panClearOfCards(originPlanesBox(), QStringLiteral("the origin planes"))) {
    // The animated move's end is no navigation of the user's; the datums'
    // places are logged again once it rests (cameraRested), the faces' too.
    // A window not exposed moves at once, as a navigation of its own.
    m_originClearMoving = !m_viewer->ViewAnimation()->IsStopped() || m_viewer->isNavigating();
    m_originClearLogPicks = true;
  }
}

double MainWindow::originModelSize(const gp_Pnt& at) const {
  return m_originDisplay.size == OriginSize::Screen ? kOriginScreenPixels * m_viewer->modelPerPixel(at)
                                                    : m_originDisplay.millimetres;
}

TopoDS_Shape MainWindow::originShape(const QJsonObject& datum) const {
  return originDatumShape(datum, m_originDisplay.style, originDrawnSize());
}

void MainWindow::placeDatumDisplay(DatumDisplay& display, const QString& occurrence, bool origin) const {
  display.occurrence = occurrence;
  if (display.shape.IsNull()) {
    return;
  }
  const bool onScreen = origin && m_originDisplay.size == OriginSize::Screen;
  if (occurrence.isEmpty()) {
    if (onScreen) {
      display.screenAnchor = gp::Origin();
    }
    return;
  }
  const TopLoc_Location placement = placementOf(occurrence);
  if (onScreen) {
    // Turn the shape in screen units. The transform persistence anchors
    // it at the occurrence's origin in model units.
    gp_Trsf turn = placement.Transformation();
    display.screenAnchor = gp_Pnt(turn.TranslationPart());
    turn.SetTranslationPart(gp_Vec(0.0, 0.0, 0.0));
    display.shape = display.shape.Moved(TopLoc_Location(turn));
  } else {
    display.shape = display.shape.Moved(placement);
  }
}

double MainWindow::datumDisplaySize(const QJsonObject& datum) {
  const double size = datum.value(QStringLiteral("display_size")).toDouble(0.0);
  return size > 0.0 ? size : kDefaultDatumSize;
}

bool MainWindow::keepsScreenSize(const QJsonObject& datum) {
  return datum.value(QStringLiteral("screen_size")).toBool();
}

TopoDS_Shape MainWindow::screenDatumShape(const QJsonObject& datum, const QString& occurrence, gp_Pnt* anchor) const {
  // Where it is drawn in millimetres (its `drawn` extent, mitcad#1827): its
  // middle and its axes; else its origin and its own axes.
  const bool plane = datum.value(QStringLiteral("type")).toString() == QLatin1String("plane");
  gp_Pnt centre;
  gp_Vec x;
  gp_Vec y;
  if (const std::optional<DrawnDatum> drawn = drawnDatum(datum); drawn && drawn->plane == plane) {
    centre = drawn->centre;
    x = drawn->xAxis;
    y = drawn->yAxis;
  } else if (plane) {
    centre = pointOf(datum.value(QStringLiteral("origin")));
    x = vectorOf(datum.value(QStringLiteral("x_axis")));
    y = vectorOf(datum.value(QStringLiteral("y_axis")));
  } else if (datum.value(QStringLiteral("type")).toString() == QLatin1String("axis")) {
    centre = pointOf(datum.value(QStringLiteral("origin")));
    x = vectorOf(datum.value(QStringLiteral("direction")));
  } else {
    return TopoDS_Shape();
  }
  const gp_Trsf placement = occurrence.isEmpty() ? gp_Trsf() : placementOf(occurrence).Transformation();
  if (anchor != nullptr) {
    *anchor = centre.Transformed(placement);
  }
  // Turned as the occurrence turns it, in screen units about the origin:
  // the transform persistence scales it about the anchor.
  gp_Trsf turn = placement;
  turn.SetTranslationPart(gp_Vec(0.0, 0.0, 0.0));
  const double half = kOriginScreenPixels * m_viewer->devicePixelRatioF() / 2.0;
  try {
    const gp_Dir along = gp_Dir(x).Transformed(turn);
    if (!plane) {
      const gp_Vec reach = gp_Vec(along) * half;
      return BRepBuilderAPI_MakeEdge(gp_Pnt(-reach.X(), -reach.Y(), -reach.Z()), gp_Pnt(reach.X(), reach.Y(), reach.Z()))
          .Edge();
    }
    const gp_Dir across = gp_Dir(y).Transformed(turn);
    const gp_Ax3 frame(gp::Origin(), along.Crossed(across), along);
    return BRepBuilderAPI_MakeFace(gp_Pln(frame), -half, half, -half, half).Face();
  } catch (const Standard_Failure&) {
    return TopoDS_Shape(); // degenerate axes: not drawn so
  }
}

void MainWindow::placeScreenDatum(DatumDisplay& display, const QJsonObject& datum, const QString& occurrence) const {
  gp_Pnt anchor;
  const TopoDS_Shape shape = screenDatumShape(datum, occurrence, &anchor);
  if (shape.IsNull()) {
    return; // drawn in millimetres as before
  }
  display.occurrence = occurrence;
  display.shape = shape;
  display.screenAnchor = anchor;
  display.keepScreenSize = true;
}

void MainWindow::updateDatumHandles() {
  if (m_viewer == nullptr) {
    return;
  }
  std::optional<DatumHandles::Target> target;
  bool screenSized = false;
  // One construction plane or axis selected, shown, while nothing else
  // runs and the design may be changed.
  const Selection selection = m_selection; // the datum's read may wait (mitcad#7748)
  const SelectionItem* item = selection.size() == 1 ? &selection.front() : nullptr;
  const DocumentSnapshot::Feature* feature = item != nullptr ? m_snapshot.feature(item->owner) : nullptr;
  if (m_mode == Mode::Idle && item != nullptr && feature != nullptr && !windowReadOnly() && !modelBusy() &&
      !m_constructionHidden && (item->kind == SelectKind::Plane || item->kind == SelectKind::Axis) &&
      (feature->type == QLatin1String("construction_plane") || feature->type == QLatin1String("construction_axis")) &&
      m_snapshot.featureShown.value(item->owner, true) && !m_snapshot.kindHidden(*feature) &&
      m_snapshot.isPlaced(item->owner) &&
      (item->occurrence.isEmpty() || m_snapshot.isOccurrenceShown(item->occurrence))) {
    try {
      const QJsonObject datum =
          queryObject({{QStringLiteral("query"), QStringLiteral("datum")}, {QStringLiteral("uid"), item->owner}});
      // Drawn at a size on the screen (Keep Screen Size, mitcad#4634): no
      // handles, which resize it in millimetres.
      screenSized = keepsScreenSize(datum);
      DatumHandles::Target shown;
      shown.uid = item->owner;
      shown.size = datumDisplaySize(datum);
      shown.height = shown.size;
      shown.stored = datum.contains(QStringLiteral("display_size")) || datum.contains(QStringLiteral("display_offset"));
      const gp_Trsf placement =
          item->occurrence.isEmpty() ? gp_Trsf() : placementOf(item->occurrence).Transformation();
      // Where it is drawn (mitcad#1827): its rectangle or line, fitted to
      // what it is made from or at its own size.
      const bool plane = datum.value(QStringLiteral("type")).toString() == QLatin1String("plane");
      if (plane) {
        // Its own axes, which its shift is measured along (mitcad#8084).
        shown.planeX = gp_Dir(vectorOf(datum.value(QStringLiteral("x_axis")))).Transformed(placement);
        shown.planeY = gp_Dir(vectorOf(datum.value(QStringLiteral("y_axis")))).Transformed(placement);
        const QJsonArray offset = datum.value(QStringLiteral("display_offset")).toArray();
        shown.offsetX = offset.at(0).toDouble(0.0);
        shown.offsetY = offset.at(1).toDouble(0.0);
      }
      if (const std::optional<DrawnDatum> drawn = drawnDatum(datum); drawn && drawn->plane == plane) {
        shown.plane = plane;
        shown.centre = drawn->centre.Transformed(placement);
        shown.xAxis = gp_Dir(drawn->xAxis).Transformed(placement);
        shown.yAxis = plane ? gp_Dir(drawn->yAxis).Transformed(placement) : gp_Dir(0, 1, 0);
        shown.size = drawn->width;
        shown.height = plane ? drawn->height : drawn->width;
        target = shown;
      } else if (plane) {
        shown.plane = true;
        shown.centre = pointOf(datum.value(QStringLiteral("origin"))).Transformed(placement);
        shown.xAxis = gp_Dir(vectorOf(datum.value(QStringLiteral("x_axis")))).Transformed(placement);
        shown.yAxis = gp_Dir(vectorOf(datum.value(QStringLiteral("y_axis")))).Transformed(placement);
        target = shown;
      } else if (datum.value(QStringLiteral("type")).toString() == QLatin1String("axis")) {
        shown.plane = false;
        shown.centre = pointOf(datum.value(QStringLiteral("origin"))).Transformed(placement);
        shown.xAxis = gp_Dir(vectorOf(datum.value(QStringLiteral("direction")))).Transformed(placement);
        target = shown;
      }
    } catch (const std::exception&) {
      target.reset(); // gone from the model, or degenerate (Standard_Failure)
    }
  }
  if (screenSized) {
    target.reset();
  }
  if (!target && m_datumHandles == nullptr) {
    return;
  }
  if (m_datumHandles == nullptr) {
    m_datumHandles = new DatumHandles(*m_viewer);
    connect(m_datumHandles, &DatumHandles::resized, this, [this](const QString& uid, double size) {
      // One undo step ("Resize Plane1"); the view draws it anew from the
      // model's answer.
      runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_datum_display_size")},
                       {QStringLiteral("uid"), uid},
                       {QStringLiteral("size"), size}});
    });
    connect(m_datumHandles, &DatumHandles::reshaped, this,
            [this](const QString& uid, double width, double height, double offsetX, double offsetY) {
              // A plane's corner (mitcad#8084): the size and the middle that
              // moved with it, one undo step ("Resize Plane1").
              runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_datum_display_size")},
                               {QStringLiteral("uid"), uid},
                               {QStringLiteral("size"), QJsonArray{width, height}},
                               {QStringLiteral("offset"), QJsonArray{offsetX, offsetY}}});
            });
    connect(m_datumHandles, &DatumHandles::moved, this, [this](const QString& uid, double offsetX, double offsetY) {
      // One undo step ("Move Plane1", mitcad#8084).
      runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_datum_display_offset")},
                       {QStringLiteral("uid"), uid},
                       {QStringLiteral("offset"), QJsonArray{offsetX, offsetY}}});
    });
    // Reset Size and Position (mitcad#1827, mitcad#8084), as in the menus.
    connect(m_datumHandles, &DatumHandles::resetRequested, this,
            [this](const QString& uid) { m_controller->resetDatumDrawing(uid); });
  }
  m_datumHandles->setTarget(target);
}

void MainWindow::viewHoveredPlane(const SelectionItem& item) {
  const SelectionItem plane = item.kind == SelectKind::Plane ? item : SelectionItem();
  if (plane == m_viewPlaneHover) {
    return;
  }
  m_viewPlaneHover = plane;
  updatePlaneNormals();
}

void MainWindow::updatePlaneNormals() {
  if (m_viewer == nullptr) {
    return;
  }
  std::vector<PlaneNormalMarkers::Marker> markers;
  const auto add = [this, &markers](const QString& uid, const QString& pointedAt) {
    // Shown as showDatums shows it, in the occurrence it is pointed at in,
    // else where the view draws it.
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
    if (feature == nullptr || feature->type != QLatin1String("construction_plane") ||
        !m_snapshot.featureShown.value(uid, true) || !m_snapshot.isPlaced(uid)) {
      return;
    }
    const QString occurrence = pointedAt.isEmpty() ? placingOccurrence(uid) : pointedAt;
    if (m_snapshot.kindHidden(*feature, occurrence) ||
        (!occurrence.isEmpty() && !m_snapshot.isOccurrenceShown(occurrence))) {
      return;
    }
    if (std::any_of(markers.begin(), markers.end(), [&uid, &occurrence](const PlaneNormalMarkers::Marker& marker) {
          return marker.uid == uid && marker.occurrence == occurrence;
        })) {
      return; // selected and hovered
    }
    const QJsonObject datum = m_browserDatums.value(uid);
    if (datum.value(QStringLiteral("origin")).toArray().size() != 3) {
      return;
    }
    const gp_Vec normal = vectorOf(datum.value(QStringLiteral("normal")));
    if (normal.Magnitude() < 1e-9) {
      return;
    }
    const gp_Trsf placement = occurrence.isEmpty() ? gp_Trsf() : placementOf(occurrence).Transformation();
    markers.push_back({uid, occurrence, pointOf(datum.value(QStringLiteral("origin"))).Transformed(placement),
                       gp_Dir(normal).Transformed(placement)});
  };
  // A command's preview has a marker of its own; an input that takes no
  // construction geometry hides it all.
  if (m_mode == Mode::Idle && !m_constructionHidden) {
    if (m_selection.size() == 1 && m_selection.front().kind == SelectKind::Plane) {
      add(m_selection.front().owner, m_selection.front().occurrence);
    }
    if (m_viewPlaneHover.isValid()) {
      add(m_viewPlaneHover.owner, m_viewPlaneHover.occurrence);
    }
    if (m_browserHoveredDatum.isValid()) {
      add(m_browserHoveredDatum.uid, m_browserHoveredDatum.occurrence);
    }
  }
  if (m_planeNormals == nullptr) {
    if (markers.empty()) {
      return;
    }
    m_planeNormals = new PlaneNormalMarkers(*m_viewer);
  }
  m_planeNormals->setMarkers(std::move(markers));
}

void MainWindow::logDrawnDatum(const QString& uid, const QJsonObject& datum) {
  const std::optional<DrawnDatum> drawn = drawnDatum(datum);
  if (!drawn) {
    return;
  }
  const auto mm = [](double value) { return QString::number(value, 'g', 6); };
  QString line = drawn->plane ? QStringLiteral("Datum %1 drawn %2 x %3 mm (%4)")
                                    .arg(uid, mm(drawn->width), mm(drawn->height), drawn->source)
                              : QStringLiteral("Datum %1 drawn %2 mm long (%3)")
                                    .arg(uid, mm(drawn->width), drawn->source);
  // Kept at a size on the screen (mitcad#4634): its pixels instead, the
  // size in millimetres it goes back to said too.
  if (keepsScreenSize(datum)) {
    line = QStringLiteral("Datum %1 drawn %2 px on the screen (Keep Screen Size; %3 mm when off)")
               .arg(uid, mm(kOriginScreenPixels), mm(drawn->width));
  }
  if (m_loggedDrawn.value(uid) == line) {
    return;
  }
  m_loggedDrawn.insert(uid, line);
  qDebug().noquote() << line;
}

} // namespace mitcad
