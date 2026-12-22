// SPDX-License-Identifier: MIT
// An Affected components row whose cut failed in an occurrence the design
// moves and turns (mitcad#5965, follow-up of mitcad#5895): the cut's
// boolean runs in the row's component, so the point its reason names is in
// that component's coordinates; the pointer over the row gives the point
// with the row's occurrence, and the view's hover paints it where that
// occurrence puts the point in the design, not where the numbers are from
// the design's origin. A row in the root and places of their own stay as
// they were.
#include "UnitTests.hpp"
#include "framework/CutTargetsPanel.hpp"
#include "framework/NoticePlaceShapes.hpp"
#include "framework/NoticePlaces.hpp"

#include <cstdio>
#include <BRep_Tool.hxx>
#include <TopoDS.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QTreeWidget>

namespace {

// A failed boolean's reason with its places' tail, the point (1, 2, 3) in
// the row's component.
const char* const kReason =
    "Cut produced an invalid shape: the tool body runs along a curved face of the body right on its seam"
    "\n[placed: {\"message\":\"x\",\"places\":[{\"kind\":\"point\",\"at\":[1.0,2.0,3.0]}],"
    "\"detail\":\"the tool body lies within 1e-07 mm of the face's seam\"}]";

// The occurrence the design moves: turned a quarter about Z, then moved
// 100 mm along X.
gp_Trsf movedPlacement() {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 1.5707963267948966); // a quarter turn
  gp_Trsf move;
  move.SetTranslation(gp_Vec(100, 0, 0));
  return move * turn;
}

QJsonObject failedRow(const QString& occurrence) {
  return {{QStringLiteral("component"), QStringLiteral("C2")},
          {QStringLiteral("occurrence"), occurrence},
          {QStringLiteral("path_name"), QStringLiteral("Root / Housing")},
          {QStringLiteral("eligible"), false},
          {QStringLiteral("checked"), false},
          {QStringLiteral("intersects"), false},
          {QStringLiteral("failed"), true},
          {QStringLiteral("reason"), QString::fromUtf8(kReason)},
          {QStringLiteral("bodies"),
           QJsonArray{QJsonObject{{QStringLiteral("body"), QStringLiteral("F4.b0")}, {QStringLiteral("checked"), false}}}}};
}

// Where the hover's point is drawn; false for no vertex.
bool drawnAt(const mitcad::NoticePlaceShape& shown, gp_Pnt& at) {
  if (shown.kind != mitcad::SelectKind::Point || shown.shape.IsNull() ||
      shown.shape.ShapeType() != TopAbs_VERTEX) {
    return false;
  }
  at = BRep_Tool::Pnt(TopoDS::Vertex(shown.shape));
  return true;
}

bool isAt(const gp_Pnt& a, double x, double y, double z) { return a.Distance(gp_Pnt(x, y, z)) < 1e-9; }

int cutTargetMovedPointTests() {
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "cut target moved point: %s\n", message);
      ++failures;
    }
  };
  const QString moved = QStringLiteral("O1/O2");
  // The window's placements by occurrence path (MainWindow::placementOf):
  // the moved one; the root and any other none.
  const auto placementOf = [&moved](const QString& occurrence) {
    return occurrence == moved ? TopLoc_Location(movedPlacement()) : TopLoc_Location();
  };

  for (const QString& occurrence : {moved, QString()}) {
    const QJsonObject scope{
        {QStringLiteral("context"),
         QJsonObject{{QStringLiteral("component"), QStringLiteral("C0")}, {QStringLiteral("occurrence"), QString()}}},
        {QStringLiteral("targets"), QJsonObject{{QStringLiteral("type"), QStringLiteral("automatic")}}}};
    const QJsonObject report{{QStringLiteral("rows"), QJsonArray{failedRow(occurrence)}},
                             {QStringLiteral("selected_components"), 0},
                             {QStringLiteral("selected_bodies"), 0}};
    mitcad::CutTargetsPanel panel;
    auto* tree = panel.findChild<QTreeWidget*>(QStringLiteral("cut_targets_list"));
    check(tree != nullptr, "the list");
    if (tree == nullptr) {
      return failures;
    }
    QJsonArray hovered;
    QObject::connect(&panel, &mitcad::CutTargetsPanel::placesHovered, &panel,
                     [&hovered](const QJsonArray& places) { hovered = places; });
    panel.setScope(scope);
    panel.setPreview(report);
    check(tree->topLevelItemCount() == 1, "one row");
    if (tree->topLevelItemCount() != 1) {
      return failures;
    }
    // The pointer over the failed row.
    emit tree->entered(tree->model()->index(0, 0));
    check(hovered.size() == 1, "the row's one place");
    if (hovered.size() != 1) {
      continue;
    }
    const QJsonObject place = hovered.at(0).toObject();
    check(place.value(QStringLiteral("kind")).toString() == QStringLiteral("point"), "a point");
    check(place.value(QStringLiteral("occurrence")).toString() == occurrence,
          occurrence.isEmpty() ? "a root row's point names no occurrence" : "the point names the row's occurrence");
    // Painted as the view's hover paints it: the notice is about no body.
    gp_Pnt at;
    check(drawnAt(mitcad::noticePlaceShape(place, TopLoc_Location(), placementOf), at), "drawn as a point");
    if (occurrence.isEmpty()) {
      check(isAt(at, 1, 2, 3), "a root row's point where its numbers are");
    } else {
      // (1, 2, 3) turned a quarter about Z is (-2, 1, 3), moved 100 mm
      // along X (98, 1, 3): where the occurrence puts the point.
      check(isAt(at, 98, 1, 3), "the moved occurrence's point where it is in the design");
    }
  }

  // Places with an occurrence of their own, and those that are no numbers,
  // stay as they are; a root occurrence adds none.
  const QJsonObject own{{QStringLiteral("kind"), QStringLiteral("point")},
                        {QStringLiteral("at"), QJsonArray{0.0, 0.0, 0.0}},
                        {QStringLiteral("occurrence"), QStringLiteral("O7")}};
  const QJsonObject face{{QStringLiteral("kind"), QStringLiteral("face")},
                         {QStringLiteral("body"), QStringLiteral("F4.b0")},
                         {QStringLiteral("name"), QStringLiteral("F4:side(c1)")}};
  const QJsonObject segment{{QStringLiteral("kind"), QStringLiteral("segment")},
                            {QStringLiteral("from"), QJsonArray{0.0, 0.0, 0.0}},
                            {QStringLiteral("to"), QJsonArray{1.0, 0.0, 0.0}}};
  const QJsonArray placed = mitcad::placesInOccurrence(QJsonArray{own, face, segment}, moved);
  check(placed.at(0).toObject() == own, "a place's own occurrence kept");
  check(placed.at(1).toObject() == face, "a face by its name as it is");
  check(placed.at(2).toObject().value(QStringLiteral("occurrence")).toString() == moved, "a segment in the row's");
  check(mitcad::placesInOccurrence(QJsonArray{segment}, QString()) == QJsonArray{segment}, "the root adds none");

  // Without an occurrence of its own, a point is where the body the notice
  // is about is placed, as before.
  const QJsonObject bodyPoint{{QStringLiteral("kind"), QStringLiteral("point")},
                              {QStringLiteral("at"), QJsonArray{1.0, 2.0, 3.0}}};
  gp_Pnt at;
  check(drawnAt(mitcad::noticePlaceShape(bodyPoint, TopLoc_Location(movedPlacement()), placementOf), at) &&
            isAt(at, 98, 1, 3),
        "a point placed as the notice's body");
  // A face is no place of numbers.
  check(mitcad::noticePlaceShape(face, TopLoc_Location(), placementOf).kind == mitcad::SelectKind::None,
        "a face is drawn by its name, not here");
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(cutTargetMovedPointTests);
