// SPDX-License-Identifier: MIT
// Coordinate System with the plane tools (mitcad#3955, GitHub
// mitcad/Mitcad#1357): a plane through a point with an edge, a sketch line
// or an axis as its normal is a Coordinate System at 0 mm Offset, its
// Origin the point and its Z Axis the direction. In the shipped default
// layout the Construct group on Solid, Surface and Sheet Parts lists it
// directly after Offset Plane Through Point, in the planes' section, and
// no longer after the points; a user's own changes to the group still
// apply. The command search finds it for "plane through point" and "plane
// normal" (its other names, added to its keywords by the registry), while
// the plane tools whose names hold those words keep their places ahead of
// it.
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/CommandSearchRank.hpp"

#include <cstdio>
#include <vector>

#include <QFile>
#include <QIODevice>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "coordinate_system_with_planes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandDef;
using mitcad::CommandLayout;
using mitcad::CommandRegistry;
using mitcad::LayoutEntry;
using mitcad::LayoutUserLayer;
namespace search = mitcad::search;

const QString kCoordinateSystem = QStringLiteral("construct.coordinate_system");

// The entries of a place as text: a command's id, "-" for a separator.
QStringList entriesOf(const std::vector<LayoutEntry>* entries) {
  QStringList list;
  if (entries == nullptr) {
    return list;
  }
  for (const LayoutEntry& entry : *entries) {
    list.append(entry.kind == LayoutEntry::Kind::Separator ? QStringLiteral("-") : entry.id);
  }
  return list;
}

CommandLayout shippedLayout() {
  QFile file(QStringLiteral(":/layout/default.json"));
  CHECK(file.open(QIODevice::ReadOnly));
  QString error;
  const CommandLayout layout = CommandLayout::fromJson(QJsonDocument::fromJson(file.readAll()).object(), &error);
  CHECK(error.isEmpty());
  return layout;
}

void layoutTests() {
  const CommandLayout layout = shippedLayout();
  for (const char* place : {"SOLID/CONSTRUCT", "SURFACE/CONSTRUCT", "MESH/CONSTRUCT", "SHEET PARTS/CONSTRUCT"}) {
    const QStringList entries = entriesOf(layout.entries(QString::fromLatin1(place)));
    CHECK(!entries.isEmpty());
    // Once, directly after Offset Plane Through Point, and the planes'
    // section ends after it.
    CHECK(entries.count(kCoordinateSystem) == 1);
    const qsizetype at = entries.indexOf(kCoordinateSystem);
    CHECK(at > 0 && entries.at(at - 1) == QStringLiteral("construct.plane_offset_point"));
    CHECK(at + 2 < entries.size() && entries.at(at + 1) == QStringLiteral("-") &&
          entries.at(at + 2) == QStringLiteral("construct.axis_cylinder"));
    // The planes before it as they were, the first separator after it.
    CHECK(entries.indexOf(QStringLiteral("-")) == at + 1);
    CHECK(entries.indexOf(QStringLiteral("construct.offset_plane")) == 0);
    CHECK(entries.indexOf(QStringLiteral("construct.plane_normal_point")) == at - 2);
    // The points' section ends with Point Along Path, the two routing
    // points after it (mitcad#3953) and Point at Body Center of Mass
    // (mitcad#4148): no section of its own any more after the points.
    const qsizetype along = entries.indexOf(QStringLiteral("construct.point_along_path"));
    CHECK(along > at);
    CHECK(along + 3 < entries.size() && entries.at(along + 1) == QStringLiteral("construct.point_offset_face") &&
          entries.at(along + 2) == QStringLiteral("construct.points_coordinates") &&
          entries.at(along + 3) == QStringLiteral("construct.point_body_center"));
    const qsizetype last = along + 3;
    CHECK(last + 1 == entries.size() || entries.at(last + 1) == QStringLiteral("-"));
    CHECK(last + 2 >= entries.size() || entries.at(last + 2) != kCoordinateSystem);
  }
  // The Surface tab still ends with the construction sets after the points.
  const QStringList surface = entriesOf(layout.entries(QStringLiteral("SURFACE/CONSTRUCT")));
  const qsizetype last = surface.indexOf(QStringLiteral("construct.point_body_center"));
  CHECK(last >= 0 && last + 2 < surface.size());
  CHECK(surface.mid(last + 1) == (QStringList{QStringLiteral("-"), QStringLiteral("surface.construction_set"),
                                              QStringLiteral("surface.deactivate_construction_set")}));

  // A user's own changes still apply: hidden stays hidden, a command added
  // after it follows it at its new place.
  QString error;
  const QByteArray saved = R"({"version": 1,
    "changes": [{"op": "hide", "place": "SURFACE/CONSTRUCT", "id": "construct.coordinate_system"},
                {"op": "add", "place": "SOLID/CONSTRUCT", "id": "solid.move", "after": "construct.coordinate_system"}]})";
  const LayoutUserLayer layer = LayoutUserLayer::fromJson(QJsonDocument::fromJson(saved).object(), &error);
  CHECK(error.isEmpty() && layer.changes.size() == 2);
  const CommandLayout applied = layer.applied(layout);
  CHECK(!entriesOf(applied.entries(QStringLiteral("SURFACE/CONSTRUCT"))).contains(kCoordinateSystem));
  const QStringList solid = entriesOf(applied.entries(QStringLiteral("SOLID/CONSTRUCT")));
  const qsizetype frame = solid.indexOf(kCoordinateSystem);
  CHECK(frame > 0 && frame + 1 < solid.size() && solid.at(frame + 1) == QStringLiteral("solid.move"));
  CHECK(entriesOf(applied.entries(QStringLiteral("SHEET PARTS/CONSTRUCT"))).contains(kCoordinateSystem));
}

void add(CommandRegistry& registry, const char* id, const char* name, const QStringList& keywords = {}) {
  CommandDef def;
  def.id = QString::fromLatin1(id);
  def.name = QString::fromLatin1(name);
  def.keywords = keywords;
  registry.add(def);
}

// The ids the search lists for `typed`, in order.
QStringList listed(const CommandRegistry& registry, const char* typed) {
  std::vector<search::Candidate> candidates;
  for (const auto& def : registry.commands()) {
    search::Candidate candidate;
    candidate.id = def->id;
    candidate.shown = def->name;
    candidate.english = def->name;
    candidate.keywords = def->keywords;
    candidate.enabled = true;
    candidates.push_back(candidate);
  }
  const search::Listing listing = search::list(candidates, search::normalizedText(QString::fromLatin1(typed)), {});
  QStringList ids;
  for (const int row : listing.rows) {
    ids.append(candidates[static_cast<size_t>(row)].id);
  }
  return ids;
}

void searchTests() {
  CommandRegistry registry;
  // The Construct group's planes and Coordinate System with its own
  // keywords (ConstructCommands.cpp); the registry adds its other names.
  add(registry, "construct.offset_plane", "Offset Plane");
  add(registry, "construct.plane_angle", "Plane at Angle");
  add(registry, "construct.plane_edge_point", "Plane Through Edge and Point");
  add(registry, "construct.plane_tangent_point", "Plane Tangent to Face at Point");
  add(registry, "construct.plane_perpendicular_point", "Plane Perpendicular to Face at Point");
  add(registry, "construct.plane_normal_point", "Plane Normal to Path at Point");
  add(registry, "construct.plane_offset_point", "Offset Plane Through Point");
  add(registry, "construct.axis_two_points", "Axis Through Two Points");
  add(registry, "construct.point_along_path", "Point Along Path");
  add(registry, "construct.coordinate_system", "Coordinate System",
      {QStringLiteral("frame"), QStringLiteral("triad"), QStringLiteral("ucs"), QStringLiteral("datum"),
       QStringLiteral("construction")});

  const CommandDef* frame = registry.find(kCoordinateSystem);
  CHECK(frame != nullptr);
  if (frame != nullptr) {
    // Its own keywords first, the plane words after them.
    CHECK(frame->keywords.front() == QStringLiteral("frame"));
    CHECK(frame->keywords.contains(QStringLiteral("plane through point")));
    CHECK(frame->keywords.contains(QStringLiteral("plane normal")));
  }

  // "plane through point": the planes through a point first (their names
  // hold the words), Coordinate System among the results.
  const QStringList through = listed(registry, "plane through point");
  CHECK(through.contains(kCoordinateSystem));
  CHECK(!through.isEmpty() && through.front() == QStringLiteral("construct.plane_offset_point"));
  // "plane normal": Plane Normal to Path at Point first, as before, then
  // Coordinate System.
  const QStringList normal = listed(registry, "plane normal");
  CHECK(normal.size() >= 2);
  CHECK(!normal.isEmpty() && normal.front() == QStringLiteral("construct.plane_normal_point"));
  CHECK(normal.contains(kCoordinateSystem));
  // The longer phrases and the typed case alike.
  CHECK(listed(registry, "Plane Normal to Edge").contains(kCoordinateSystem));
  CHECK(listed(registry, "plane normal to axis").contains(kCoordinateSystem));
  CHECK(listed(registry, "point and normal").contains(kCoordinateSystem));
  // Its name and its own keywords still find it first.
  CHECK(listed(registry, "coordinate system").value(0) == kCoordinateSystem);
  CHECK(listed(registry, "ucs").value(0) == kCoordinateSystem);
  // A word in no name or keyword finds nothing of it.
  CHECK(!listed(registry, "plane tangent").contains(kCoordinateSystem));
}

int coordinateSystemWithPlanesTests() {
  failures = 0;
  layoutTests();
  searchTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(coordinateSystemWithPlanesTests);
