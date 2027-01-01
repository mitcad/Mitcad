// SPDX-License-Identifier: MIT
// Move/Copy's point picks made visible (mitcad#3544, GitHub
// mitcad/Mitcad#1191, app/COMMANDS.md "Point picks in close-up"): while
// Origin Point or Target Point takes the picks, the point a click takes is
// marked under the pointer, and a press held still opens, beside the pick
// list (view/PickListView.cpp), a close-up twice as large of the area
// around the pointer (view/PickCloseUp.hpp) whose marks choose the list's
// rows. Picking itself (what the list offers, what a click takes, ranking,
// sensitivity and depth) is the view's as before.
#include <cstddef>
#include <optional>
#include <vector>

#include <QColor>
#include <QPainter>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_Point.hxx>
#include <AIS_Shape.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_CurveType.hxx>
#include <Geom_Point.hxx>
#include <SelectMgr_EntityOwner.hxx>
#include <SelectMgr_SelectableObject.hxx>
#include <StdSelect_BRepOwner.hxx>
#include <StdSelect_ViewerSelector3d.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>

#include "../OcctViewer.hpp"
#include "../framework/Theme.hpp"
#include "PickCloseUp.hpp"
#include "PickCloseUpPlace.hpp"
#include "PickList.hpp"
#include "ViewPaintLayer.hpp"
#include "mitcad/geometry/datum.hpp"

namespace mitcad {

void OcctViewer::setPointPickCue(const QString& input, bool facePoints) {
  m_pointPickFaces = facePoints;
  if (input == m_pointPickInput) {
    return;
  }
  // Another input takes the picks (or none): a list that shows the
  // close-up of the one before goes with it.
  if (m_pickCloseUp != nullptr && m_pickCloseUp->isOpen()) {
    closePickList(QStringLiteral("input changed"));
  }
  m_pointPickInput = input;
  // The layer that draws the mark, made here rather than in a frame (the
  // hover's mark changes as the view draws one), hidden until it marks.
  if (!input.isEmpty() && m_pointCueLayer == nullptr && !m_context.IsNull()) {
    m_pointCueLayer = addPaintLayer(
        QStringLiteral("point pick cue"),
        [this](QPainter& painter) {
          if (m_pointCueAt) {
            paintPointPickCue(painter, toWidgetF(*m_pointCueAt), pointCueTint());
          }
        },
        this);
  }
  updatePointHoverCue();
}

std::optional<gp_Pnt> OcctViewer::pointPickAt(const occ::handle<SelectMgr_EntityOwner>& owner) const {
  if (owner.IsNull() || !owner->HasSelectable()) {
    return std::nullopt;
  }
  // Where the last pick found the pointer on it: for what has no point of
  // its own (a point drawn at a size of its own on the screen).
  std::optional<gp_Pnt> picked;
  const occ::handle<StdSelect_ViewerSelector3d>& selector = m_context->MainSelector();
  for (int rank = 1; rank <= selector->NbPicked(); ++rank) {
    if (selector->Picked(rank) == owner) {
      picked = pickedPointOf(rank); // a face's exact one for Points on Faces (mitcad#4114)
      break;
    }
  }
  const occ::handle<SelectMgr_SelectableObject>& selectable = owner->Selectable();
  if (!selectable->TransformPersistence().IsNull()) {
    return picked;
  }
  // The point in the object's own coordinates: a vertex's or a point's
  // place, a circular edge's centre (what Move/Copy takes of it).
  std::optional<gp_Pnt> own;
  TopoDS_Shape shape;
  const occ::handle<StdSelect_BRepOwner> brep = occ::handle<StdSelect_BRepOwner>::DownCast(owner);
  if (!brep.IsNull() && brep->HasShape()) {
    shape = brep->Shape();
  } else if (const occ::handle<AIS_Shape> object = occ::handle<AIS_Shape>::DownCast(selectable); !object.IsNull()) {
    shape = object->Shape();
  } else if (const occ::handle<AIS_Point> point = occ::handle<AIS_Point>::DownCast(selectable);
             !point.IsNull() && !point->Component().IsNull()) {
    own = point->Component()->Pnt();
  }
  if (!shape.IsNull()) {
    if (shape.ShapeType() == TopAbs_VERTEX) {
      own = BRep_Tool::Pnt(TopoDS::Vertex(shape));
    } else if (shape.ShapeType() == TopAbs_EDGE) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(shape));
      if (curve.GetType() == GeomAbs_Circle) {
        own = curve.Circle().Location();
      } else if (curve.GetType() == GeomAbs_Line) {
        // A straight edge's middle (mitcad#5474).
        own = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
      }
    } else if (shape.ShapeType() == TopAbs_FACE) {
      if (!m_pointPickFaces) {
        return std::nullopt; // the input takes the face's plane (mitcad#8201)
      }
      // A planar face's middle (mitcad#5474), as the model takes it: the
      // centre of its area put on its plane; also a flat face stored as a
      // spline, which picks call a plane (mitcad#5642). Not for Points on
      // Faces, whose picks are where the clicks hit (mitcad#4114).
      if (!m_exactFacePicks) {
        own = geometry::flat_face_middle(TopoDS::Face(shape));
      }
    } else {
      // A point drawn as a shape of one vertex (a compound).
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
      TopExp::MapShapes(shape, TopAbs_VERTEX, vertices);
      if (vertices.Extent() == 1) {
        own = BRep_Tool::Pnt(TopoDS::Vertex(vertices(1)));
      }
    }
  }
  if (!own) {
    return picked;
  }
  // Where the object is drawn (an occurrence's placement).
  if (selectable->HasTransformation()) {
    own->Transform(selectable->Transformation());
  }
  return own;
}

QColor OcctViewer::pointCueTint() const {
  // The input's hover colour (setInputHoverColor), the view's Hover where
  // that is under 3:1 against the background, and Hover darker or lighter
  // where that is too (readableHoverColor), as a pick's provisional marker
  // (mitcad#3467).
  QColor top;
  QColor bottom;
  backgroundColors(top, bottom);
  const QColor background((top.red() + bottom.red()) / 2, (top.green() + bottom.green()) / 2,
                          (top.blue() + bottom.blue()) / 2);
  return readableHoverColor(m_hoverColor, background, viewColor(ColorRole::Hover, m_backgroundDark));
}

void OcctViewer::updatePointHoverCue() {
  // While the close-up is open the row under the pointer has the mark
  // (hoverPickListRow); while the list is open alone, none.
  if (!m_pointPickInput.isEmpty() && m_pickCloseUp != nullptr && m_pickCloseUp->isOpen()) {
    return;
  }
  if (pickListOpen()) {
    setPointCueAt(std::nullopt, QString());
    return;
  }
  std::optional<gp_Pnt> at;
  QString item;
  // The point a click takes: what the hover found, if the input takes it
  // (accepts(): the filter's kinds and the input's test). As a command
  // starts no frame may have come since the selection's highlight under the
  // pointer went: its owner names nothing then (mitcad#7824).
  const occ::handle<SelectMgr_EntityOwner>& hovered = m_hoveredOwner.owner();
  if (!m_pointPickInput.isEmpty() && !m_pickingSuspended && !hovered.IsNull() && accepts(hovered)) {
    if (const std::optional<SelectionItem> found = itemFor(hovered)) {
      at = pointPickAt(hovered);
      item = found->logDescription();
    }
  }
  setPointCueAt(at, item);
}

void OcctViewer::setPointCueAt(const std::optional<gp_Pnt>& at, const QString& item) {
  m_pointCueAt = at;
  if (m_pointCueLayer != nullptr) {
    m_pointCueLayer->setShown(at.has_value());
    if (at) {
      m_pointCueLayer->update();
    }
  }
  QString line = QStringLiteral("none");
  if (at && width() > 0) {
    const QPoint place = mapTo(window(), toWidgetF(*at).toPoint());
    line = QStringLiteral("%1 at %2,%3").arg(item, QString::number(place.x()), QString::number(place.y()));
  }
  if (line != m_loggedPointCue) {
    m_loggedPointCue = line;
    qDebug().noquote() << QStringLiteral("View point pick cue: %1").arg(line);
  }
}

void OcctViewer::openPickCloseUp() {
  if (m_pickList == nullptr || !m_pickList->isOpen() || m_pickListEntries.empty()) {
    return;
  }
  // The hover's mark goes; a row or a mark under the pointer marks its
  // point.
  setPointCueAt(std::nullopt, QString());
  // Beside the list where it has room, the list and the pressed place
  // left in sight; the list alone where it has none.
  const std::optional<CloseUpLayout> layout = closeUpLayout(
      m_pickListPosition, rect(), rect().marginsRemoved(m_overlayInsets), m_pickList->geometry(), coveredRects());
  if (!layout) {
    qDebug().noquote() << QStringLiteral("Pick close-up: no room");
    return;
  }
  // `drawn`: what the picture shows, the source on the enlarged view's
  // device pixels; the marks are placed by it (mitcad#3738).
  QRectF drawn = layout->source;
  const QImage picture = closeUpPicture(layout->source, kCloseUpZoom, &drawn);
  if (picture.isNull()) {
    qDebug().noquote() << QStringLiteral("Pick close-up: the view could not draw it");
    return;
  }
  // A mark at each point the list offers that lies in it; points that
  // share a place share the mark (its first row), the list keeps them all.
  std::vector<PickCloseUp::Mark> offered;
  const QRectF inside(QPointF(0.0, 0.0), QSizeF(layout->place.size()));
  for (std::size_t row = 0; row < m_pickListEntries.size(); ++row) {
    const std::optional<gp_Pnt>& point = m_pickListEntries[row].point;
    if (!point) {
      continue;
    }
    const QPointF at = closeUpPoint(toWidgetF(*point), drawn);
    if (inside.contains(at)) {
      offered.push_back({static_cast<int>(row), at});
    }
  }
  // One mark per place on the screen (closeUpDistinctMarks): the nearest
  // row's, as the rows come nearest first.
  std::vector<QPointF> places;
  places.reserve(offered.size());
  for (const PickCloseUp::Mark& mark : offered) {
    places.push_back(mark.at);
  }
  std::vector<PickCloseUp::Mark> marks;
  for (const int kept : closeUpDistinctMarks(places)) {
    marks.push_back(offered[static_cast<std::size_t>(kept)]);
  }
  if (m_pickCloseUp == nullptr) {
    m_pickCloseUp = new PickCloseUp(this);
    // A mark under the pointer is its row under it; a click on it chooses
    // the row as a click on the row does.
    connect(m_pickCloseUp, &PickCloseUp::rowHovered, this, [this](int row) {
      if (m_pickList != nullptr && m_pickList->isOpen()) {
        m_pickList->hoverRow(row);
      }
    });
    connect(m_pickCloseUp, &PickCloseUp::rowChosen, this, &OcctViewer::choosePickListRow);
  }
  m_pickList->setCompanion(m_pickCloseUp);
  m_loggedCloseUpRow = -1;
  const QColor tint = pointCueTint();
  m_pickCloseUp->open(picture, layout->place, marks, tint);
  const QPoint corner = mapTo(window(), layout->place.topLeft());
  const QPoint from = mapTo(window(), layout->source.topLeft().toPoint());
  qDebug().noquote() << QStringLiteral("Pick close-up at %1,%2: %3x%4, 2x of %5x%6 at %7,%8: %9 points")
                            .arg(QString::number(corner.x()), QString::number(corner.y()),
                                 QString::number(layout->place.width()), QString::number(layout->place.height()),
                                 QString::number(qRound(layout->source.width())),
                                 QString::number(qRound(layout->source.height())), QString::number(from.x()),
                                 QString::number(from.y()), QString::number(static_cast<int>(marks.size())));
  // Its scale at the view's device pixel ratio (the picture's pixels per
  // pixel of the close-up) and the marks' contrast on the view's
  // background (mitcad#3738: the light and dark views, high DPI).
  {
    QColor top;
    QColor bottom;
    backgroundColors(top, bottom);
    const QColor background((top.red() + bottom.red()) / 2, (top.green() + bottom.green()) / 2,
                            (top.blue() + bottom.blue()) / 2);
    qDebug().noquote() << QStringLiteral("Pick close-up picture: %1x%2 px at ratio %3 for %4x%5, "
                                         "marks %6 at %7:1 on %8")
                              .arg(QString::number(picture.width()), QString::number(picture.height()),
                                   QString::number(picture.devicePixelRatio()),
                                   QString::number(layout->place.width()), QString::number(layout->place.height()),
                                   tint.name(), QString::number(contrastRatio(tint, background), 'f', 1),
                                   background.name());
  }
  // Where a click takes each mark, for UI tests.
  for (const PickCloseUp::Mark& mark : marks) {
    const SelectionItem& item = m_pickListEntries[static_cast<std::size_t>(mark.row)].item;
    const QPoint place = m_pickCloseUp->mapTo(window(), mark.at.toPoint());
    qDebug().noquote() << QStringLiteral("Pick close-up point %1 %2 [%3] at %4,%5")
                              .arg(QString::number(mark.row + 1), item.logDescription(), pickListWords(item),
                                   QString::number(place.x()), QString::number(place.y()));
  }
}

void OcctViewer::closePickCloseUp() {
  if (m_pickList != nullptr) {
    m_pickList->setCompanion(nullptr);
  }
  m_loggedCloseUpRow = -1;
  if (m_pickCloseUp == nullptr || !m_pickCloseUp->isOpen()) {
    return;
  }
  m_pickCloseUp->dismiss();
  qDebug().noquote() << QStringLiteral("Pick close-up closed");
  // The row's mark goes; the hover's comes again with the next hover.
  setPointCueAt(std::nullopt, QString());
}

} // namespace mitcad
