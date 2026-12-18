// SPDX-License-Identifier: MIT
// The Surface tab's Curves group (mitcad#3532, GitHub mitcad/Mitcad#1166):
// in the shipped default layout it comes before Construct and holds the
// curve workflows that go with surfaces: Curve on Face and Offset Curve at
// home there, Isoparametric Curve, Blend Curve, Intersection Curve and
// Projected Curve (mitcad#4962) as
// second places (repeats) whose home stays the Solid tab's Create › Curves
// submenu; the tab's other groups keep their places and commands. Both
// Curves menus list the same curve commands (mitcad#5358, GitHub
// mitcad/Mitcad#1727): Solid › Create › Curves holds Curve on Face and
// Offset Curve as repeats, the Curves group Helix Curve, 3D Equation Curve,
// Composite Curve and Curve Through Points as repeats, each command's home
// and shortcut unchanged. Helix, which makes a body, is in Solid › Create
// after Loft, as Surface Helix after Surface Loft, not in Curves.
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"

#include <cstdio>
#include <vector>

#include <QFile>
#include <QIODevice>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonParseError>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "surface_curves_group.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandLayout;
using mitcad::LayoutEntry;

const QString kCurves = QStringLiteral("SURFACE/CURVES");

// The command ids of a place, in order (a submenu's commands in it), and
// those with a button.
QStringList idsOf(const std::vector<LayoutEntry>* entries, bool buttons = false) {
  QStringList ids;
  if (entries == nullptr) {
    return ids;
  }
  for (const LayoutEntry& entry : *entries) {
    if (entry.kind == LayoutEntry::Kind::Command && (!buttons || entry.button)) {
      ids.append(entry.id);
    } else if (entry.kind == LayoutEntry::Kind::Submenu) {
      ids += idsOf(&entry.entries, buttons);
    }
  }
  return ids;
}

QStringList groupsOf(const CommandLayout& layout, const QString& tab) {
  QStringList keys;
  if (const mitcad::LayoutTab* found = layout.tab(tab)) {
    for (const mitcad::LayoutGroup& group : found->groups) {
      keys << group.key;
    }
  }
  return keys;
}

int surfaceCurvesGroupTests() {
  QFile file(QStringLiteral(":/layout/default.json"));
  CHECK(file.open(QIODevice::ReadOnly));
  QJsonParseError parse;
  const QJsonDocument document = QJsonDocument::fromJson(file.readAll(), &parse);
  CHECK(parse.error == QJsonParseError::NoError);
  QString error;
  const CommandLayout layout = CommandLayout::fromJson(document.object(), &error);
  CHECK(error.isEmpty());
  // Create Sketch first, the Solid tab's Construct and Select last, the
  // Curves group before Construct.
  CHECK(groupsOf(layout, QStringLiteral("SURFACE")) ==
        (QStringList{QStringLiteral("CREATE"), QStringLiteral("MODIFY"), QStringLiteral("CURVES"),
                     QStringLiteral("CONSTRUCT"), QStringLiteral("SELECT")}));
  CHECK(idsOf(layout.entries(kCurves)) ==
        (QStringList{QStringLiteral("surface.curve_on_face"), QStringLiteral("solid.isoparametric_curve"),
                     QStringLiteral("solid.blend_curve"), QStringLiteral("solid.intersection_curve"),
                     QStringLiteral("solid.projected_curve"), QStringLiteral("surface.offset_curve"),
                     QStringLiteral("solid.helix_curve"), QStringLiteral("solid.equation_curve"),
                     QStringLiteral("solid.composite_curve"), QStringLiteral("solid.curve_through_points")}));
  CHECK(idsOf(layout.entries(kCurves), true) ==
        (QStringList{QStringLiteral("surface.curve_on_face"), QStringLiteral("solid.blend_curve"),
                     QStringLiteral("solid.intersection_curve"), QStringLiteral("surface.offset_curve")}));
  // The new commands' home is the Curves group; the others are repeats
  // there, at home in Solid › Create.
  CHECK(layout.home(QStringLiteral("surface.curve_on_face")).tab == QStringLiteral("SURFACE"));
  CHECK(layout.home(QStringLiteral("surface.curve_on_face")).group == QStringLiteral("CURVES"));
  CHECK(layout.home(QStringLiteral("surface.offset_curve")).group == QStringLiteral("CURVES"));
  if (const std::vector<LayoutEntry>* entries = layout.entries(kCurves)) {
    for (const LayoutEntry& entry : *entries) {
      if (entry.kind == LayoutEntry::Kind::Command) {
        CHECK(entry.repeat == entry.id.startsWith(QStringLiteral("solid.")));
      }
    }
  }
  for (const char* id :
       {"solid.isoparametric_curve", "solid.blend_curve", "solid.intersection_curve", "solid.projected_curve",
        "solid.helix_curve", "solid.equation_curve", "solid.composite_curve", "solid.curve_through_points"}) {
    const QString command = QString::fromLatin1(id);
    CHECK(layout.home(command).tab == QStringLiteral("SOLID"));
    CHECK(layout.home(command).group == QStringLiteral("CREATE"));
    // Its home first, in Create's Curves submenu; the Curves group among
    // its repeats (the menu bar's places after them).
    const QStringList places = layout.placesOf(command);
    CHECK(!places.isEmpty() && places.first() == QStringLiteral("SOLID/CREATE/Curves"));
    CHECK(places.contains(kCurves));
  }
  // Solid › Create › Curves keeps its curve commands and their order
  // (Projected Curve after Intersection Curve, mitcad#4962), Curve on Face
  // and Offset Curve after them as repeats (mitcad#5358).
  QStringList solidCurves;
  std::vector<LayoutEntry> solidCurveEntries;
  if (const std::vector<LayoutEntry>* create = layout.entries(QStringLiteral("SOLID/CREATE"))) {
    for (const LayoutEntry& entry : *create) {
      if (entry.kind == LayoutEntry::Kind::Submenu && entry.id == QStringLiteral("Curves")) {
        solidCurves = idsOf(&entry.entries);
        solidCurveEntries = entry.entries;
      }
    }
  }
  CHECK(solidCurves == (QStringList{QStringLiteral("solid.intersection_curve"), QStringLiteral("solid.projected_curve"),
                                    QStringLiteral("solid.helix_curve"), QStringLiteral("solid.equation_curve"),
                                    QStringLiteral("solid.isoparametric_curve"), QStringLiteral("solid.blend_curve"),
                                    QStringLiteral("solid.composite_curve"),
                                    QStringLiteral("solid.curve_through_points"),
                                    QStringLiteral("surface.curve_on_face"), QStringLiteral("surface.offset_curve")}));
  for (const LayoutEntry& entry : solidCurveEntries) {
    if (entry.kind == LayoutEntry::Kind::Command) {
      CHECK(entry.repeat == entry.id.startsWith(QStringLiteral("surface.")));
      CHECK(!entry.button);
    }
  }
  // Both Curves menus list the same curve commands.
  QStringList surfaceSorted = idsOf(layout.entries(kCurves));
  QStringList solidSorted = solidCurves;
  surfaceSorted.sort();
  solidSorted.sort();
  CHECK(surfaceSorted == solidSorted);
  // Curve on Face's and Offset Curve's home stays the Curves group, their
  // repeat in Solid › Create › Curves among their places.
  for (const char* id : {"surface.curve_on_face", "surface.offset_curve"}) {
    const QString command = QString::fromLatin1(id);
    const QStringList places = layout.placesOf(command);
    CHECK(!places.isEmpty() && places.first() == kCurves);
    CHECK(places.contains(QStringLiteral("SOLID/CREATE/Curves")));
  }
  // Helix makes a body: in Solid › Create after Loft, not in Curves.
  const QStringList solidCreate = idsOf(layout.entries(QStringLiteral("SOLID/CREATE")));
  CHECK(!solidCurves.contains(QStringLiteral("solid.helix")));
  CHECK(solidCreate.indexOf(QStringLiteral("solid.helix")) == solidCreate.indexOf(QStringLiteral("solid.loft")) + 1);
  CHECK(solidCreate.count(QStringLiteral("solid.helix")) == 1);
  CHECK(layout.home(QStringLiteral("solid.helix")).tab == QStringLiteral("SOLID"));
  CHECK(layout.home(QStringLiteral("solid.helix")).group == QStringLiteral("CREATE"));
  CHECK(layout.placesOf(QStringLiteral("solid.helix")).first() == QStringLiteral("SOLID/CREATE"));
  // The Surface tab's Create and Modify keep their commands.
  CHECK(idsOf(layout.entries(QStringLiteral("SURFACE/CREATE"))).first() == QStringLiteral("sketch.create"));
  CHECK(!idsOf(layout.entries(QStringLiteral("SURFACE/CREATE"))).contains(QStringLiteral("surface.curve_on_face")));
  CHECK(idsOf(layout.entries(QStringLiteral("SURFACE/MODIFY"))).contains(QStringLiteral("surface.trim")));
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(surfaceCurvesGroupTests);
