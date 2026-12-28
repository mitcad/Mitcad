// SPDX-License-Identifier: MIT
// What a feature uses of another, drawn in the view (mitcad#7005; the
// Dependencies window's chosen row, app/COMMANDS.md "Dependencies of a design
// object"): the faces, edges, vertices, sketch curves and points and
// construction geometry that the `dependencies` query's branch names, each
// as the view draws a picked reference, at the occurrence it was picked at.
// Nothing is selected and nothing takes a click.
//
// A body's faces and edges are those of the body as the feature found it
// (Document::body_shape_before): a filleted edge is gone from the body the
// view shows.
//
// frameShownGeometry brings into view what showUsedGeometry or shownResult
// last measured; it moves the camera and nothing else.
#include "MainWindow.hpp"

#include <algorithm>
#include <array>
#include <exception>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

#include "OcctViewer.hpp"
#include "commands/CommandSupport.hpp"
#include "framework/BodyParts.hpp"
#include "framework/OpeningEdges.hpp"
#include "view/FramedCorners.hpp"
#include "view/SelectionLook.hpp"
#include "view/ViewReveal.hpp"

namespace mitcad {

namespace {

// Adds a shape's faces, and its edges on their own, to the count.
void count(const TopoDS_Shape& shape, ShownGeometry& shown) {
  if (shape.IsNull()) {
    return;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  shown.faces += faces.Extent();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  for (TopExp_Explorer it(shape, TopAbs_EDGE, TopAbs_FACE); it.More(); it.Next()) {
    edges.Add(it.Current());
  }
  shown.edges += edges.Extent();
}

// The free edges a `free_edges` item means: an opening's, or the one of it
// nearest a point, or every opening's; only those that bound its `faces`
// when it lists any.
std::vector<int> freeEdges(const geometry::Shape& body, const QJsonObject& item) {
  std::vector<int> found;
  const QJsonObject opening = item.value(QStringLiteral("opening")).toObject();
  const QJsonArray at = item.value(QStringLiteral("at")).toArray();
  if (opening.isEmpty()) {
    for (int i = 0; i < body.edge_count(); ++i) {
      if (openingOfEdge(body, i)) {
        found.push_back(i);
      }
    }
  } else if (at.size() == 3) {
    const std::array<double, 3> point{at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
    if (const auto edge = freeEdgeAt(body, opening, point)) {
      found.push_back(*edge);
    }
  } else {
    found = openingEdges(body, opening);
  }
  const QJsonArray names = item.value(QStringLiteral("faces")).toArray();
  if (names.isEmpty()) {
    return found;
  }
  std::vector<int> faces;
  for (const QJsonValue& name : names) {
    const std::vector<int> named = body.matching_faces(name.toString().toStdString());
    faces.insert(faces.end(), named.begin(), named.end());
  }
  found.erase(std::remove_if(found.begin(), found.end(),
                             [&body, &faces](int edge) {
                               const std::array<int, 2> beside = body.edge_faces(edge);
                               return std::none_of(faces.begin(), faces.end(), [&beside](int face) {
                                 return face == beside[0] || face == beside[1];
                               });
                             }),
              found.end());
  return found;
}

} // namespace

std::vector<HighlightDisplay> MainWindow::usedGeometryHighlights(const QString& feature, const QJsonArray& geometry) {
  std::vector<HighlightDisplay> drawn;
  const std::shared_ptr<void> batch = itemShapeBatch(); // each sketch is read once
  // A body as the feature found it; one that was not there yet, or whose
  // history is not built, as it is now.
  QHash<QString, std::shared_ptr<geometry::Shape>> bodies;
  const auto bodyOf = [this, &bodies, &feature](const QString& uid) {
    auto known = bodies.constFind(uid);
    if (known == bodies.cend()) {
      std::shared_ptr<geometry::Shape> shape =
          idleDocument().body_shape_before(feature.toStdString(), uid.toStdString());
      known = bodies.insert(uid, shape ? shape : bodyShape(uid));
    }
    return *known;
  };
  const auto add = [&drawn](const SelectionItem& item, const TopoDS_Shape& shape,
                            const std::shared_ptr<geometry::Shape>& body) {
    if (shape.IsNull()) {
      return;
    }
    HighlightDisplay shown{item, shape, selectionColor()};
    shown.fillColor = selectedFaceColor();
    shown.pickable = false;
    shown.body = body;
    drawn.push_back(std::move(shown));
  };
  for (const QJsonValue& value : geometry) {
    const QJsonObject item = value.toObject();
    const QString kind = item.value(QStringLiteral("kind")).toString();
    const QString name = item.value(QStringLiteral("name")).toString();
    const QJsonValue source = item.value(QStringLiteral("source"));
    const QString at = source.toString();
    if (!source.isString() || (!at.isEmpty() && !m_placements.contains(at))) {
      continue; // its component is placed nowhere
    }
    SelectionItem other;
    if (kind == QStringLiteral("sketch_curve") || kind == QStringLiteral("sketch_point")) {
      other = SelectionItem{kind == QStringLiteral("sketch_curve") ? SelectKind::SketchCurve : SelectKind::SketchPoint,
                            item.value(QStringLiteral("sketch")).toString(), name, QString()};
    } else if (kind == QStringLiteral("datum")) {
      other = cmd::itemOf(item.value(QStringLiteral("feature")), model());
    } else if (kind == QStringLiteral("mount")) {
      other = mountFrameItem(name);
    }
    if (other.isValid()) {
      other.occurrence = at;
      add(other, itemShape(other), nullptr);
      continue;
    }
    const SelectKind part = kind == QStringLiteral("face")     ? SelectKind::Face
                            : kind == QStringLiteral("vertex") ? SelectKind::Vertex
                            : kind == QStringLiteral("edge") || kind == QStringLiteral("free_edges")
                                ? SelectKind::Edge
                                : SelectKind::None;
    if (part == SelectKind::None) {
      continue;
    }
    // On the body named, else on the first that has the name.
    const QString named = item.value(QStringLiteral("body")).toString();
    const QStringList searched = named.isEmpty() ? bodyUids() : QStringList{named};
    for (const QString& uid : searched) {
      const std::shared_ptr<geometry::Shape> body = bodyOf(uid);
      if (!body) {
        continue;
      }
      const TopoDS_Shape shape = kind == QStringLiteral("free_edges")
                                     ? bodyPart(*body, SelectKind::Edge, freeEdges(*body, item))
                                     : namedPart(*body, part, name.toStdString());
      if (shape.IsNull()) {
        continue;
      }
      add(SelectionItem{part, uid, name, QString(), at}, shape.Moved(placementOf(at)),
          part == SelectKind::Vertex ? nullptr : body);
      break;
    }
  }
  return drawn;
}

ShownGeometry MainWindow::showUsedGeometry(const QString& feature, const QJsonArray& geometry) {
  const bool had = !m_usedGeometry.empty();
  m_usedGeometry.clear();
  m_usedGeometrySelection = m_selection;
  m_framedCorners.clear();
  // A job's document is the worker's; when it ends with the design changed,
  // the window reads its rows and shows the chosen one again.
  if (!geometry.isEmpty() && !modelBusy()) {
    try {
      m_usedGeometry = usedGeometryHighlights(feature, geometry);
    } catch (const std::exception&) {
      m_usedGeometry.clear(); // gone from the model
    }
  }
  ShownGeometry shown;
  Bnd_Box box;
  for (const HighlightDisplay& used : m_usedGeometry) {
    count(used.shape, shown);
    const auto datum = m_browserDatums.constFind(used.item.owner);
    if (datum != m_browserDatums.cend() && keepsScreenSize(datum.value()) &&
        kConstructionGeometry.testFlag(used.item.kind)) {
      // Drawn at a size on the screen, its shape is in device pixels: where
      // it is, not how large.
      const QJsonArray origin = datum.value().value(QStringLiteral("origin")).toArray();
      if (origin.size() == 3) {
        box.Add(gp_Pnt(origin.at(0).toDouble(), origin.at(1).toDouble(), origin.at(2).toDouble())
                    .Transformed(placementOf(used.item.occurrence).Transformation()));
      }
      continue;
    }
    BRepBndLib::Add(used.shape, box);
  }
  m_framedCorners = framedCorners(box);
  if (had || !m_usedGeometry.empty()) {
    const auto redraw = [this] {
      if (m_mode == Mode::Command && m_session) {
        m_session->refreshHighlights();
      } else {
        updateIdleHighlights();
      }
    };
    // The highlights read the document, which is a running job's.
    if (modelBusy()) {
      whenIdle(this, redraw);
    } else {
      redraw();
    }
  }
  return shown;
}

ShownGeometry MainWindow::shownResult(const SelectionItem& item) {
  ShownGeometry shown;
  m_framedCorners.clear();
  // A feature's result is drawn as the Timeline's hover, which only the idle
  // view draws (updateIdleHighlights).
  if (!item.isValid() || modelBusy() || (item.kind == SelectKind::Feature && m_mode != Mode::Idle)) {
    return shown;
  }
  Bnd_Box box;
  const TopoDS_Shape result = itemShape(item);
  if (!result.IsNull()) {
    count(result, shown);
    BRepBndLib::Add(result, box);
  }
  // A Fillet's or a Chamfer's picked edges, which the hover draws too, as
  // polylines (mitcad#957).
  int inputs = 0;
  const TopoDS_Shape lines = featureInputLines(item, &inputs);
  if (!lines.IsNull()) {
    shown.edges += inputs;
    BRepBndLib::Add(lines, box);
  }
  m_framedCorners = framedCorners(box);
  return shown;
}

QString MainWindow::frameShownGeometry() { return revealInView(*m_viewer, m_framedCorners, true); }

} // namespace mitcad
