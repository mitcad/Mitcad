// SPDX-License-Identifier: MIT
// The panel side of two lugs bridged (mitcad#3822, GitHub mitcad/Mitcad#1321),
// on a command state:
// - Blend Surface: an edge of each lug selected before the command goes
//   to First Edges and Second Edges, a body each in pick order (the
//   selection's own routing put both into First Edges, which takes any
//   number, and the blend failed with "Select edges and faces of one
//   body."); edges of one body, of three bodies, or with Second Edges
//   already filled stay where they are. A side holding two bodies' edges is
//   refused naming that field (First Edges or Second Edges, the input the
//   failure is about); open faces of two bodies, or of another body than
//   the side's edges, name First Open Edges Of; one body per side passes.
// - Surface Loft: a chain of a body's edges as the first or last section
//   offers Free, Tangent to Face (mitcad#4438, GitHub mitcad/Mitcad#1517)
//   and Perpendicular to Face, both of these with a Face, no point
//   condition; Tangent to Face is Free again once the sections are sketch
//   curves, and a face section's Tangent keeps its label and no Face; a point's
//   Point Sharp and Point Tangent stay offered at a point, a profile's and a
//   face's choices as before. A Point Tangent chosen while the panel offered
//   it at an edge (0.83.0) is set back to Free once the sections are
//   edges; a condition the section takes stays, and a point's ends, which
//   have no Free, are left as they are.
// - Blend Surface between two simple surfaces (mitcad#4096, GitHub
//   mitcad/Mitcad#1389): an open edge of each one-face surface selected
//   before the command, in either order, goes to a side of its own as that
//   single edge.
#include "UnitTests.hpp"
#include "commands/BlendSides.hpp"
#include "commands/LoftEnds.hpp"
#include "framework/Command.hpp"

#include <array>
#include <cstdio>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "blend_sides.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::Built;
using mitcad::CommandState;
using mitcad::SelectionItem;
using mitcad::SelectKind;
using namespace mitcad::cmd;

const QString kFirst = QStringLiteral("from_edges");
const QString kSecond = QStringLiteral("to_edges");

SelectionItem edge(const QString& body, const QString& name) {
  return {SelectKind::Edge, body, name, QStringLiteral("line")};
}

SelectionItem face(const QString& body, const QString& name) {
  return {SelectKind::Face, body, name, QStringLiteral("plane")};
}

void preselectionTests() {
  // One edge of each lug, the second lug's picked first: a side each.
  CommandState state;
  state.setItems(kFirst, {edge(QStringLiteral("F3.b0"), QStringLiteral("E2")),
                          edge(QStringLiteral("F2.b0"), QStringLiteral("E1"))});
  splitBlendPreselection(state);
  CHECK(state.items(kFirst).size() == 1);
  CHECK(state.items(kFirst).first().owner == QStringLiteral("F3.b0"));
  CHECK(state.items(kSecond).size() == 1);
  CHECK(state.items(kSecond).first().owner == QStringLiteral("F2.b0"));
  Built result;
  CHECK(blendSideOfOneBody(state, QStringLiteral("from"), result));
  CHECK(blendSideOfOneBody(state, QStringLiteral("to"), result));
  CHECK(result.error.isEmpty());

  // Chains of two edges each, picked in turns: each body's chain in order.
  CommandState chains;
  chains.setItems(kFirst, {edge(QStringLiteral("F2.b0"), QStringLiteral("E1")),
                           edge(QStringLiteral("F3.b0"), QStringLiteral("E3")),
                           edge(QStringLiteral("F2.b0"), QStringLiteral("E2")),
                           edge(QStringLiteral("F3.b0"), QStringLiteral("E4"))});
  splitBlendPreselection(chains);
  CHECK(chains.items(kFirst).size() == 2);
  CHECK(chains.items(kFirst).first().name == QStringLiteral("E1"));
  CHECK(chains.items(kFirst).last().name == QStringLiteral("E2"));
  CHECK(chains.items(kSecond).size() == 2);
  CHECK(chains.items(kSecond).first().name == QStringLiteral("E3"));

  // One body (a same-body blend): First Edges keeps both.
  CommandState same;
  same.setItems(kFirst, {edge(QStringLiteral("F2.b0"), QStringLiteral("E1")),
                         edge(QStringLiteral("F2.b0"), QStringLiteral("E2"))});
  splitBlendPreselection(same);
  CHECK(same.items(kFirst).size() == 2);
  CHECK(same.items(kSecond).isEmpty());

  // Three bodies: ambiguous, left for explicit picks.
  CommandState three;
  three.setItems(kFirst, {edge(QStringLiteral("F2.b0"), QStringLiteral("E1")),
                          edge(QStringLiteral("F3.b0"), QStringLiteral("E2")),
                          edge(QStringLiteral("F4.b0"), QStringLiteral("E3"))});
  splitBlendPreselection(three);
  CHECK(three.items(kFirst).size() == 3);
  CHECK(three.items(kSecond).isEmpty());

  // Second Edges filled already: nothing moves.
  CommandState filled;
  filled.setItems(kFirst, {edge(QStringLiteral("F2.b0"), QStringLiteral("E1")),
                           edge(QStringLiteral("F3.b0"), QStringLiteral("E2"))});
  filled.setItems(kSecond, {edge(QStringLiteral("F4.b0"), QStringLiteral("E3"))});
  splitBlendPreselection(filled);
  CHECK(filled.items(kFirst).size() == 2);
  CHECK(filled.items(kSecond).size() == 1);
}

void mixedSideTests() {
  // Both lugs' edges in First Edges: that field is named.
  CommandState state;
  state.setItems(kFirst, {edge(QStringLiteral("F2.b0"), QStringLiteral("E1")),
                          edge(QStringLiteral("F3.b0"), QStringLiteral("E2"))});
  Built result;
  CHECK(!blendSideOfOneBody(state, QStringLiteral("from"), result));
  CHECK(result.input == kFirst);
  CHECK(result.error.startsWith(QStringLiteral("First Edges has edges of more than one body")));
  CHECK(result.error.contains(QStringLiteral("Second Edges")));
  CHECK(!result.error.contains(QStringLiteral("F2")));

  // In Second Edges: that one.
  CommandState second;
  second.setItems(kFirst, {edge(QStringLiteral("F2.b0"), QStringLiteral("E1"))});
  second.setItems(kSecond, {edge(QStringLiteral("F2.b0"), QStringLiteral("E3")),
                            edge(QStringLiteral("F3.b0"), QStringLiteral("E2"))});
  Built refused;
  CHECK(blendSideOfOneBody(second, QStringLiteral("from"), refused));
  CHECK(!blendSideOfOneBody(second, QStringLiteral("to"), refused));
  CHECK(refused.input == kSecond);
  CHECK(refused.error.startsWith(QStringLiteral("Second Edges has edges of more than one body")));

  // Open faces of another body than the side's edges.
  CommandState faces;
  faces.setItems(kFirst, {edge(QStringLiteral("F2.b0"), QStringLiteral("E1"))});
  faces.setItems(QStringLiteral("from_open_faces"), {face(QStringLiteral("F5.b0"), QStringLiteral("F5:top"))});
  Built other;
  CHECK(!blendSideOfOneBody(faces, QStringLiteral("from"), other));
  CHECK(other.input == QStringLiteral("from_open_faces"));
  CHECK(other.error.startsWith(QStringLiteral("First Open Edges Of is of another body than First Edges")));

  // Open faces of two bodies.
  CommandState twoFaces;
  twoFaces.setItems(QStringLiteral("from_open_faces"), {face(QStringLiteral("F5.b0"), QStringLiteral("F5:top")),
                                                         face(QStringLiteral("F6.b0"), QStringLiteral("F6:top"))});
  Built open;
  CHECK(!blendSideOfOneBody(twoFaces, QStringLiteral("from"), open));
  CHECK(open.input == QStringLiteral("from_open_faces"));
  CHECK(open.error.startsWith(QStringLiteral("First Open Edges Of has faces of more than one body")));

  // Nothing picked yet: not this check's to refuse.
  const CommandState empty;
  Built nothing;
  CHECK(blendSideOfOneBody(empty, QStringLiteral("to"), nothing));
}

bool offers(const CommandState& state, bool last, const QString& value) {
  for (const auto& choice : loftEndChoices(state, last)) {
    if (choice.first == value) {
      return true;
    }
  }
  return false;
}

void loftEndTests() {
  const QString start = QStringLiteral("start_condition");
  const QString end = QStringLiteral("end_condition");
  // The lugs' facing edges as the two sections.
  CommandState edges;
  edges.setItems(QStringLiteral("sections"), {edge(QStringLiteral("F2.b0"), QStringLiteral("E1")),
                                              edge(QStringLiteral("F3.b0"), QStringLiteral("E2"))});
  for (const bool last : {false, true}) {
    CHECK(offers(edges, last, QStringLiteral("free")));
    CHECK(offers(edges, last, QStringLiteral("perpendicular")));
    CHECK(!offers(edges, last, QStringLiteral("point_tangent")));
    CHECK(!offers(edges, last, QStringLiteral("point_sharp")));
    CHECK(!offers(edges, last, QStringLiteral("direction")));
    CHECK(!offers(edges, last, QStringLiteral("smooth")));
    // Tangent to Face (mitcad#4438): Free, Tangent to Face and
    // Perpendicular to Face, in that order.
    const auto& choices = loftEndChoices(edges, last);
    CHECK(choices.size() == 3);
    if (choices.size() == 3) {
      CHECK(choices[0].first == QStringLiteral("free") && choices[0].second == QStringLiteral("Free"));
      CHECK(choices[1].first == QStringLiteral("tangent") && choices[1].second == QStringLiteral("Tangent to Face"));
      CHECK(choices[2].first == QStringLiteral("perpendicular") &&
            choices[2].second == QStringLiteral("Perpendicular to Face"));
    }
    // Both take a Face at a chain of edges; Free none.
    CHECK(loftEndTakesFace(edges, last, QStringLiteral("tangent")));
    CHECK(loftEndTakesFace(edges, last, QStringLiteral("perpendicular")));
    CHECK(!loftEndTakesFace(edges, last, QStringLiteral("free")));
  }
  // Point Tangent at both ends, as the panel offered it there: Free again.
  edges.setChoice(start, QStringLiteral("point_tangent"));
  edges.setChoice(end, QStringLiteral("point_tangent"));
  settleLoftEnds(edges);
  CHECK(edges.choice(start) == QStringLiteral("free"));
  CHECK(edges.choice(end) == QStringLiteral("free"));
  // Perpendicular to Face, which an edge takes, stays.
  edges.setChoice(end, QStringLiteral("perpendicular"));
  settleLoftEnds(edges);
  CHECK(edges.choice(end) == QStringLiteral("perpendicular"));
  // So does Tangent to Face (mitcad#4438); once the sections are sketch
  // curves, which take no tangent, it is Free again.
  CommandState tangent;
  tangent.setItems(QStringLiteral("sections"), {edge(QStringLiteral("F2.b0"), QStringLiteral("E1")),
                                                edge(QStringLiteral("F3.b0"), QStringLiteral("E2"))});
  tangent.setChoice(start, QStringLiteral("tangent"));
  tangent.setChoice(end, QStringLiteral("tangent"));
  settleLoftEnds(tangent);
  CHECK(tangent.choice(start) == QStringLiteral("tangent"));
  CHECK(tangent.choice(end) == QStringLiteral("tangent"));
  tangent.setItems(QStringLiteral("sections"),
                   {{SelectKind::SketchCurve, QStringLiteral("F4"), QStringLiteral("c1"), QStringLiteral("line")},
                    {SelectKind::SketchCurve, QStringLiteral("F5"), QStringLiteral("c1"), QStringLiteral("line")}});
  settleLoftEnds(tangent);
  CHECK(tangent.choice(start) == QStringLiteral("free"));
  CHECK(tangent.choice(end) == QStringLiteral("free"));

  // A point first, edges last: the point keeps its own conditions.
  CommandState point;
  point.setItems(QStringLiteral("sections"), {{SelectKind::Vertex, QStringLiteral("F2.b0"), QStringLiteral("V1"),
                                               QString()},
                                              edge(QStringLiteral("F3.b0"), QStringLiteral("E2"))});
  CHECK(offers(point, false, QStringLiteral("point_tangent")));
  CHECK(offers(point, false, QStringLiteral("point_sharp")));
  CHECK(!offers(point, false, QStringLiteral("free")));
  point.setChoice(start, QStringLiteral("point_tangent"));
  point.setChoice(end, QStringLiteral("point_tangent"));
  settleLoftEnds(point);
  CHECK(point.choice(start) == QStringLiteral("point_tangent"));
  CHECK(point.choice(end) == QStringLiteral("free"));
  // A point's end left Free (a loaded loft's sharp tip, or the default
  // before the point was picked): Point Sharp, which it offers (mitcad#4290).
  point.setChoice(start, QStringLiteral("free"));
  settleLoftEnds(point);
  CHECK(point.choice(start) == QStringLiteral("point_sharp"));

  // Profiles and faces as before.
  CommandState profiles;
  profiles.setItems(QStringLiteral("sections"),
                    {{SelectKind::Profile, QStringLiteral("F1"), QStringLiteral("r{c1}"), QStringLiteral("plane")},
                     face(QStringLiteral("F2.b0"), QStringLiteral("F2:end"))});
  CHECK(offers(profiles, false, QStringLiteral("direction")));
  CHECK(loftEndChoices(profiles, false).size() == 3);
  CHECK(offers(profiles, true, QStringLiteral("tangent")));
  CHECK(offers(profiles, true, QStringLiteral("smooth")));
  CHECK(loftEndChoices(profiles, true).size() == 4);
  // A face section's Tangent keeps its label and takes no Face (mitcad#4438).
  for (const auto& choice : loftEndChoices(profiles, true)) {
    if (choice.first == QStringLiteral("tangent")) {
      CHECK(choice.second == QStringLiteral("Tangent"));
    }
  }
  CHECK(!loftEndTakesFace(profiles, true, QStringLiteral("tangent")));
  CHECK(loftEndTakesFace(profiles, true, QStringLiteral("perpendicular")));
  const CommandState none;
  CHECK(loftEndChoices(none, false).size() == 3);
}

// An open edge of a one-face surface as the view names it (mitcad#4096):
// its opening and its middle.
SelectionItem openEdge(const QString& body, const QString& face, const std::array<double, 3>& middle) {
  return mitcad::freeEdgeItem(body, QJsonObject{{QStringLiteral("faces"), QJsonArray{face}}}, middle);
}

void openEdgeTests() {
  // Two simple surfaces apart (GitHub mitcad/Mitcad#1389): an open edge of
  // each selected before Blend Surface, in either order, goes to a side of
  // its own, as single free edges, and each side is one body's.
  const SelectionItem first = openEdge(QStringLiteral("F2.b0"), QStringLiteral("F2:side(c1)"), {20.0, 0.0, 5.0});
  const SelectionItem second = openEdge(QStringLiteral("F4.b0"), QStringLiteral("F4:side(c1)"), {40.0, 0.0, 5.0});
  CHECK(mitcad::isFreeEdge(first) && mitcad::isFreeEdge(second));
  const std::array<std::pair<SelectionItem, SelectionItem>, 2> orders = {std::pair{first, second},
                                                                         std::pair{second, first}};
  for (const auto& [a, b] : orders) {
    CommandState state;
    state.setItems(kFirst, {a, b});
    splitBlendPreselection(state);
    CHECK(state.items(kFirst).size() == 1);
    CHECK(state.items(kFirst).first().owner == a.owner);
    CHECK(state.items(kFirst).first().name == a.name);
    CHECK(state.items(kSecond).size() == 1);
    CHECK(state.items(kSecond).first().owner == b.owner);
    CHECK(state.items(kSecond).first().name == b.name);
    Built result;
    CHECK(blendSideOfOneBody(state, QStringLiteral("from"), result));
    CHECK(blendSideOfOneBody(state, QStringLiteral("to"), result));
    CHECK(result.error.isEmpty());
  }
}

} // namespace

int blendSidesTests() {
  failures = 0;
  preselectionTests();
  mixedSideTests();
  loftEndTests();
  openEdgeTests();
  return failures;
}
MITCAD_UNIT_TEST(blendSidesTests);
