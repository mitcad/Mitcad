// SPDX-License-Identifier: MIT
// A sketch's origin chosen on its plane (mitcad#3204, GitHub
// mitcad/Mitcad#775; sketch/SketchOrigin.hpp):
// - a vertex, a circular or straight edge and a construction point are
//   origins, sent as the model takes them; the design's origin point, a
//   face, an ellipse's edge and a sketch point are not;
// - a definition's origin read back as the item that shows it, the face's
//   center as none;
// - Create Sketch's selection of a plane or planar face with a point beside
//   it, in either order, and not a point of another occurrence.
#include "UnitTests.hpp"

#include <cstdio>

#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include "sketch/SketchOrigin.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_origin.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

SelectionItem item(SelectKind kind, const QString& owner, const QString& name = QString(),
                   const QString& geometry = QString(), const QString& occurrence = QString()) {
  SelectionItem picked;
  picked.kind = kind;
  picked.owner = owner;
  picked.name = name;
  picked.geometry = geometry;
  picked.occurrence = occurrence;
  return picked;
}

const QString kVertexName = QStringLiteral("V{F2:a|F2:b|F2:c}");
const QString kEdgeName = QStringLiteral("E{F2:end(r{c1})|F2:side(c1)}");
const QString kFace = QStringLiteral("F2:end(r{c1})");

} // namespace

int sketchOriginTests() {
  failures = 0;
  const SelectionItem vertex = item(SelectKind::Vertex, QStringLiteral("F2.b0"), kVertexName);
  const SelectionItem circle = item(SelectKind::Edge, QStringLiteral("F2.b0"), kEdgeName, QStringLiteral("circle"));
  const SelectionItem line = item(SelectKind::Edge, QStringLiteral("F2.b0"), kEdgeName, QStringLiteral("line"));
  const SelectionItem ellipse = item(SelectKind::Edge, QStringLiteral("F2.b0"), kEdgeName, QStringLiteral("ellipse"));
  const SelectionItem point = item(SelectKind::Point, QStringLiteral("F7"));
  const SelectionItem designOrigin = item(SelectKind::Point, QStringLiteral("origin"));
  const SelectionItem face = item(SelectKind::Face, QStringLiteral("F2.b0"), kFace, QStringLiteral("plane"));
  const SelectionItem sketchPoint = item(SelectKind::SketchPoint, QStringLiteral("F1"), QStringLiteral("p3"));

  // What can be an origin, and what the model is sent.
  CHECK(sketch::isOriginPick(vertex));
  CHECK(sketch::isOriginPick(circle));
  CHECK(sketch::isOriginPick(line));
  CHECK(sketch::isOriginPick(point));
  CHECK(!sketch::isOriginPick(ellipse));
  CHECK(!sketch::isOriginPick(designOrigin));
  CHECK(!sketch::isOriginPick(face));
  CHECK(!sketch::isOriginPick(sketchPoint));
  const QString body = QStringLiteral("F2.b0");
  CHECK(sketch::originRef(vertex) ==
        QJsonValue(QJsonObject{{QStringLiteral("vertex"), kVertexName}, {QStringLiteral("body"), body}}));
  CHECK(sketch::originRef(circle) ==
        QJsonValue(QJsonObject{{QStringLiteral("edge"), kEdgeName}, {QStringLiteral("body"), body}}));
  // An edge read back from a definition has no curve type: still sent.
  CHECK(sketch::originRef(item(SelectKind::Edge, body, kEdgeName)) == sketch::originRef(circle));
  CHECK(sketch::originRef(point) == QJsonValue(QJsonObject{{QStringLiteral("point"), QStringLiteral("F7")}}));
  CHECK(sketch::originRef(face).isNull());
  CHECK(sketch::faceCenterOrigin() == QStringLiteral("face_center"));
  CHECK(sketch::isFaceCenterOrigin(QJsonValue(QStringLiteral("face_center"))));
  CHECK(!sketch::isFaceCenterOrigin(sketch::originRef(vertex)));

  // A definition's origin read back as its item, in the occurrence given.
  const auto backVertex = sketch::originItem(sketch::originRef(vertex), QStringLiteral("O1"));
  CHECK(backVertex.has_value() && backVertex->kind == SelectKind::Vertex && backVertex->name == kVertexName &&
        backVertex->owner == QStringLiteral("F2.b0") && backVertex->occurrence == QStringLiteral("O1"));
  const auto backEdge = sketch::originItem(sketch::originRef(circle));
  CHECK(backEdge.has_value() && backEdge->kind == SelectKind::Edge && backEdge->name == kEdgeName);
  const auto backPoint = sketch::originItem(sketch::originRef(point));
  CHECK(backPoint.has_value() && backPoint->kind == SelectKind::Point && backPoint->owner == QStringLiteral("F7"));
  CHECK(!sketch::originItem(QJsonValue(QStringLiteral("face_center"))).has_value());
  CHECK(!sketch::originItem(QJsonValue()).has_value());
  CHECK(!sketch::originItem(QJsonObject{{QStringLiteral("vertex"), kVertexName}}).has_value());

  // Create Sketch's selection: a support and a point, either order.
  const auto isSupport = [](const SelectionItem& picked) {
    return picked.kind == SelectKind::Plane ||
           (picked.kind == SelectKind::Face && picked.geometry == QStringLiteral("plane"));
  };
  const auto faceFirst = sketch::supportAndOrigin({face, vertex}, isSupport);
  CHECK(faceFirst.has_value() && faceFirst->first == 0 && faceFirst->second == 1);
  const auto pointFirst = sketch::supportAndOrigin({circle, face}, isSupport);
  CHECK(pointFirst.has_value() && pointFirst->first == 1 && pointFirst->second == 0);
  const SelectionItem xy = item(SelectKind::Plane, QStringLiteral("xy"));
  CHECK(sketch::supportAndOrigin({xy, point}, isSupport).has_value());
  CHECK(!sketch::supportAndOrigin({face}, isSupport).has_value());
  CHECK(!sketch::supportAndOrigin({face, vertex, point}, isSupport).has_value());
  CHECK(!sketch::supportAndOrigin({vertex, point}, isSupport).has_value());
  CHECK(!sketch::supportAndOrigin({face, designOrigin}, isSupport).has_value());
  // A point of another occurrence than the face's.
  const SelectionItem elsewhere =
      item(SelectKind::Vertex, QStringLiteral("F2.b0"), kVertexName, QString(), QStringLiteral("O2"));
  CHECK(!sketch::supportAndOrigin({face, elsewhere}, isSupport).has_value());
  return failures;
}
MITCAD_UNIT_TEST(sketchOriginTests);
