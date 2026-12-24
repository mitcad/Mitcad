// SPDX-License-Identifier: MIT
// Saved Loft and Surface Loft features edited in their panels (mitcad#4625,
// GitHub mitcad/Mitcad#1608; commands/LoftEdit.hpp). A panel has one Chain
// Selection: an edited loft's rails chained differently are written as
// saved while their picks and Chain Selection stay as loaded, and a planar
// path saved reversed stays reversed. Two saved sections of sketch curves
// on one plane, which a new loft's picks would make one section, stay two
// while curves added to one join it. The notice names the input that still
// blocks an edit, numbered as the panel lists it, without ids. Inputs the
// panel cannot show are kept picks written as saved while alone, replaced
// by picks beside them (mitcad#4669).
#include "UnitTests.hpp"
#include "commands/LoftEdit.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "loft_edit.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::SelectionItem;
using mitcad::SelectKind;
using mitcad::Selection;
using namespace mitcad::cmd;

SelectionItem curve(const QString& sketch, const QString& name) {
  return SelectionItem{SelectKind::SketchCurve, sketch, name, QStringLiteral("line")};
}

QJsonObject sketchPath(const QString& sketch, const QStringList& curves) {
  return QJsonObject{{QStringLiteral("sketch"), sketch},
                     {QStringLiteral("curves"), QJsonArray::fromStringList(curves)}};
}

void chainTests() {
  // Rail 1 chained, rail 2 not, as a scripted loft saves them; the panel
  // loads Chain Selection on.
  const Selection rail1{curve(QStringLiteral("F12"), QStringLiteral("c1"))};
  const Selection rail2{curve(QStringLiteral("F12"), QStringLiteral("c2"))};
  QJsonObject chained = sketchPath(QStringLiteral("F12"), {QStringLiteral("c1")});
  chained.insert(QStringLiteral("chain"), true);
  QJsonObject kept;
  keepPathFlags(kept, rail1, chained);
  keepPathFlags(kept, rail2, sketchPath(QStringLiteral("F12"), {QStringLiteral("c2")}));
  keepPanelChain(kept, true);
  // Unchanged: each rail as saved.
  CHECK(pathChainFlag(kept, rail1, true));
  CHECK(!pathChainFlag(kept, rail2, true));
  // Chain Selection cleared: every rail takes it.
  CHECK(!pathChainFlag(kept, rail1, false));
  CHECK(!pathChainFlag(kept, rail2, false));
  // A rail picked anew, or rail 2's picks changed: the panel's.
  const Selection rail3{curve(QStringLiteral("F12"), QStringLiteral("c3"))};
  CHECK(pathChainFlag(kept, rail3, true));
  const Selection longer{curve(QStringLiteral("F12"), QStringLiteral("c2")),
                         curve(QStringLiteral("F12"), QStringLiteral("c3"))};
  CHECK(pathChainFlag(kept, longer, true));
  // A new loft keeps nothing: the panel's.
  CHECK(pathChainFlag(QJsonObject(), rail1, true));
  CHECK(!pathChainFlag(QJsonObject(), rail1, false));
  // A centre line, which no Chain Selection holds: as saved, else not.
  CHECK(pathSavedChain(kept, rail1));
  CHECK(!pathSavedChain(kept, rail2));
  CHECK(!pathSavedChain(kept, rail3));
}

void reversedTests() {
  // A planar centre line saved reversed (a 3D sketch turned into 2D).
  const Selection line{curve(QStringLiteral("F8"), QStringLiteral("c1")),
                       curve(QStringLiteral("F8"), QStringLiteral("c2"))};
  QJsonObject saved = sketchPath(QStringLiteral("F8"), {QStringLiteral("c1"), QStringLiteral("c2")});
  saved.insert(QStringLiteral("reversed"), true);
  QJsonObject kept;
  keepPathFlags(kept, line, saved);
  QJsonValue written = sketchPath(QStringLiteral("F8"), {QStringLiteral("c1"), QStringLiteral("c2")});
  addKeptReversed(written, kept, line);
  CHECK(written.toObject().value(QStringLiteral("reversed")).toBool());
  // Picked again otherwise: as the panel writes it.
  const Selection other{curve(QStringLiteral("F8"), QStringLiteral("c2"))};
  QJsonValue changed = sketchPath(QStringLiteral("F8"), {QStringLiteral("c2")});
  addKeptReversed(changed, kept, other);
  CHECK(!changed.toObject().contains(QStringLiteral("reversed")));
  // A 3D sketch's typed path keeps its direction by its own means.
  QJsonValue spatial = QJsonObject{{QStringLiteral("spatial_sketch"), QStringLiteral("F8")},
                                   {QStringLiteral("curves"), QJsonArray{QStringLiteral("c1"), QStringLiteral("c2")}}};
  addKeptReversed(spatial, kept, line);
  CHECK(!spatial.toObject().contains(QStringLiteral("reversed")));
}

// As Loft groups its picks: sketch curves one after another one section
// (their sketches taken to lie on one plane), anything else one each.
QVector<Selection> curvesTogether(const Selection& picks) {
  QVector<Selection> groups;
  for (const SelectionItem& item : picks) {
    if (item.kind == SelectKind::SketchCurve && !groups.isEmpty() &&
        groups.last().first().kind == SelectKind::SketchCurve) {
      groups.last().append(item);
    } else {
      groups.append(Selection{item});
    }
  }
  return groups;
}

void sectionTests() {
  const SelectionItem a1 = curve(QStringLiteral("F1"), QStringLiteral("c1"));
  const SelectionItem a2 = curve(QStringLiteral("F1"), QStringLiteral("c2"));
  const SelectionItem a3 = curve(QStringLiteral("F1"), QStringLiteral("c3"));
  const SelectionItem b1 = curve(QStringLiteral("F2"), QStringLiteral("c1"));
  const SelectionItem p{SelectKind::Profile, QStringLiteral("F3"), QStringLiteral("r{c1}"), QStringLiteral("plane")};
  const QJsonArray kept = sectionGroupKeys({Selection{a1, a2}, Selection{b1}, Selection{p}});
  // A new loft's picks make the two sections of curves one.
  CHECK(curvesTogether(Selection{a1, a2, b1, p}).size() == 2);
  // The edited loft's stay three, as saved.
  const QVector<Selection> same = keptSectionGroups(Selection{a1, a2, b1, p}, kept, curvesTogether);
  CHECK(same.size() == 3);
  CHECK(same.value(0) == (Selection{a1, a2}));
  CHECK(same.value(1) == Selection{b1});
  CHECK(same.value(2) == Selection{p});
  // A curve added after the first section's joins it.
  const QVector<Selection> added = keptSectionGroups(Selection{a1, a2, a3, b1, p}, kept, curvesTogether);
  CHECK(added.size() == 3);
  CHECK(added.value(0) == (Selection{a1, a2, a3}));
  // A curve taken out of the first section: the rest still a section.
  const QVector<Selection> fewer = keptSectionGroups(Selection{a1, b1, p}, kept, curvesTogether);
  CHECK(fewer.size() == 3);
  CHECK(fewer.value(0) == Selection{a1});
  // Reordered: each saved section whole in its new place.
  const QVector<Selection> moved = keptSectionGroups(Selection{p, b1, a1, a2}, kept, curvesTogether);
  CHECK(moved.size() == 3);
  CHECK(moved.value(0) == Selection{p});
  CHECK(moved.value(2) == (Selection{a1, a2}));
  // A new loft keeps nothing: grouped as picked.
  CHECK(keptSectionGroups(Selection{a1, a2, b1, p}, QJsonArray(), curvesTogether).size() == 2);
}

bool none(const QString& text) {
  // No ids or names of the model in a notice.
  return !text.contains(QStringLiteral("F1")) && !text.contains(QStringLiteral("F12")) &&
         !text.contains(QStringLiteral("c1"));
}

void blockerTests() {
  const QJsonObject rail = sketchPath(QStringLiteral("F12"), {QStringLiteral("c1")});
  const QJsonObject line{{QStringLiteral("start"), QJsonArray{0, 0, 0}}, {QStringLiteral("end"), QJsonArray{0, 0, 10}}};
  const QJsonObject point{{QStringLiteral("type"), QStringLiteral("point")},
                          {QStringLiteral("point"), QJsonArray{0, 0, 30}}};
  const QJsonObject profile{{QStringLiteral("type"), QStringLiteral("profile")},
                            {QStringLiteral("sketch"), QStringLiteral("F1")},
                            {QStringLiteral("region"), QStringLiteral("r{c1}")}};
  QJsonObject loft{{QStringLiteral("type"), QStringLiteral("loft")},
                   {QStringLiteral("sections"), QJsonArray{profile, point}},
                   {QStringLiteral("rails"), QJsonArray{rail, line}}};
  // Every input shown: nothing blocks.
  LoftInputChecks all;
  all.section = [](const QJsonObject&) { return true; };
  all.rail = [](const QJsonValue&) { return true; };
  all.centerline = [](const QJsonValue&) { return true; };
  CHECK(loftEditBlocker(loft, LoftPanel::Solid, all).isEmpty());
  CHECK(loftEditBlocker(loft, LoftPanel::Solid, LoftInputChecks()).isEmpty());
  // A point the panel cannot pick, numbered as Profiles lists it.
  LoftInputChecks points = all;
  points.section = [](const QJsonObject& section) {
    return section.value(QStringLiteral("type")).toString() != QStringLiteral("point");
  };
  const QString solidPoint = loftEditBlocker(loft, LoftPanel::Solid, points);
  CHECK(solidPoint == QStringLiteral("Profile 2 is a point the panel cannot pick."));
  CHECK(none(solidPoint));
  QJsonObject surface = loft;
  surface.insert(QStringLiteral("surface"), true);
  CHECK(loftEditBlocker(surface, LoftPanel::Surface, points) ==
        QStringLiteral("Section 2 is a point the panel cannot pick."));
  // A rail of fixed geometry, and one of curves the panel cannot list.
  LoftInputChecks lines = all;
  lines.rail = [](const QJsonValue& path) { return path.toObject().contains(QStringLiteral("curves")); };
  const QString fixed = loftEditBlocker(loft, LoftPanel::Solid, lines);
  CHECK(fixed == QStringLiteral("Rail 2 is a path of fixed geometry, which the panel cannot pick."));
  CHECK(none(fixed));
  LoftInputChecks curves = all;
  curves.rail = [](const QJsonValue&) { return false; };
  CHECK(loftEditBlocker(loft, LoftPanel::Solid, curves) ==
        QStringLiteral("Rail 1 holds curves or edges the panel cannot show."));
  // A centre line of fixed geometry.
  QJsonObject centred{{QStringLiteral("type"), QStringLiteral("loft")},
                      {QStringLiteral("sections"), QJsonArray{profile, profile}},
                      {QStringLiteral("centerline"), line}};
  LoftInputChecks centre = all;
  centre.centerline = [](const QJsonValue&) { return false; };
  CHECK(loftEditBlocker(centred, LoftPanel::Solid, centre) ==
        QStringLiteral("The centerline is a path of fixed geometry, which the panel cannot pick."));
  CHECK(loftEditBlocker(centred, LoftPanel::Solid, all).isEmpty());
  // A chain of edges Surface Loft cannot show.
  QJsonObject edges{{QStringLiteral("type"), QStringLiteral("loft")},
                    {QStringLiteral("surface"), true},
                    {QStringLiteral("sections"),
                     QJsonArray{QJsonObject{{QStringLiteral("type"), QStringLiteral("curves")},
                                            {QStringLiteral("sketch"), QStringLiteral("F1")},
                                            {QStringLiteral("curves"), QJsonArray{QStringLiteral("c1")}}},
                                QJsonObject{{QStringLiteral("type"), QStringLiteral("edges")},
                                            {QStringLiteral("body"), QStringLiteral("F2.b0")}}}}};
  LoftInputChecks chains = all;
  chains.section = [](const QJsonObject& section) {
    return section.value(QStringLiteral("type")).toString() != QStringLiteral("edges");
  };
  CHECK(loftEditBlocker(edges, LoftPanel::Surface, chains) ==
        QStringLiteral("Section 2 is a chain of edges the panel cannot show."));
}

void panelTests() {
  const QJsonObject solid{{QStringLiteral("type"), QStringLiteral("loft")}};
  const QJsonObject surface{{QStringLiteral("type"), QStringLiteral("loft")}, {QStringLiteral("surface"), true}};
  CHECK(loftPanelEdits(solid, LoftPanel::Solid));
  CHECK(!loftPanelEdits(solid, LoftPanel::Surface));
  CHECK(loftPanelEdits(surface, LoftPanel::Surface));
  CHECK(!loftPanelEdits(surface, LoftPanel::Solid));
}

// Inputs the panel cannot show (mitcad#4669): a kept pick holds the saved
// value unchanged, says what it is in words, is written alone as saved,
// and gives way to picks beside it.
void keptTests() {
  const QJsonObject line{{QStringLiteral("start"), QJsonArray{-10, 0, 0}},
                         {QStringLiteral("end"), QJsonArray{-10, 0, 20}}};
  const SelectionItem rail = keptPath(line);
  CHECK(mitcad::isKeptInput(rail));
  CHECK(rail.geometry == QStringLiteral("fixed_path"));
  CHECK(mitcad::keptInputValue(rail) == QJsonValue(line));
  CHECK(rail.reference() == QJsonValue(line));
  CHECK(mitcad::keptInputText(rail) == QStringLiteral("Fixed path, kept as saved"));
  CHECK(keptAlone(Selection{rail}) == QJsonValue(line));
  // A curve picked beside it replaces it.
  const Selection both{rail, curve(QStringLiteral("F10"), QStringLiteral("c4"))};
  CHECK(keptAlone(both).isUndefined());
  CHECK(withoutKept(both) == (Selection{curve(QStringLiteral("F10"), QStringLiteral("c4"))}));
  CHECK(keptAlone(Selection()).isUndefined());
  CHECK(!mitcad::isKeptInput(curve(QStringLiteral("F10"), QStringLiteral("c4"))));
  CHECK(mitcad::keptInputValue(curve(QStringLiteral("F10"), QStringLiteral("c4"))).isUndefined());

  // A point section given as coordinates, a profile of curves, and a
  // section of sketch curves, each in its own words.
  const QJsonObject point{{QStringLiteral("type"), QStringLiteral("point")},
                          {QStringLiteral("point"), QJsonObject{{QStringLiteral("point"), QJsonArray{0, 0, 40}}}}};
  CHECK(keptSectionWhat(point) == QStringLiteral("fixed_point"));
  CHECK(mitcad::keptInputText(keptSection(point)) == QStringLiteral("Fixed point, kept as saved"));
  CHECK(keptSection(point).reference() == QJsonValue(point));
  const QJsonObject profile{{QStringLiteral("type"), QStringLiteral("profile_curves")}};
  CHECK(keptSectionWhat(profile) == QStringLiteral("profile_curves"));
  CHECK(mitcad::keptInputText(keptSection(profile)) == QStringLiteral("Profile of curves, kept as saved"));
  const QJsonObject curves{{QStringLiteral("type"), QStringLiteral("curves")}};
  CHECK(keptSectionWhat(curves) == QStringLiteral("curves"));
  CHECK(keptSectionWhat(QJsonObject{{QStringLiteral("type"), QStringLiteral("face")}}) == QStringLiteral("section"));
  // A match of fixed points.
  const QJsonObject match{{QStringLiteral("points"), QJsonArray{QJsonObject{{QStringLiteral("point"),
                                                                              QJsonArray{10, 0, 0}}}}}};
  const SelectionItem matchItem = mitcad::keptInputItem(match, QStringLiteral("match"));
  CHECK(mitcad::keptInputText(matchItem) == QStringLiteral("Matching points, kept as saved"));
  CHECK(keptAlone(Selection{matchItem}) == QJsonValue(match));
}

} // namespace

int loftEditTests() {
  failures = 0;
  chainTests();
  reversedTests();
  sectionTests();
  blockerTests();
  panelTests();
  keptTests();
  return failures;
}
MITCAD_UNIT_TEST(loftEditTests);
