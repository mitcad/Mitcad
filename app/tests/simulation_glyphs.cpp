// SPDX-License-Identifier: MIT
// A simulation study's glyphs (mitcad#3881, simulate/SimulationGlyphs.hpp):
// the simulation_glyphs answer read (a glyph whose arrays are not whole
// triangles, segments or points left out), the log line the UI tests
// read, and the lines that draw them: a support's cone (a fixed one with
// its bar), an arrow's shaft and head (a moment's two heads) and a
// pressure's hatching inside its faces; the same as lit solids, and the
// glyphs of a shape between its rest and its deformed places (mitcad#6728).
#include "UnitTests.hpp"
#include "simulate/SimulationGlyphs.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "simulation_glyphs.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::simulate::GlyphSet;
using mitcad::simulate::StudyGlyph;

QJsonObject glyph(const char* kind, const char* name, const char* type) {
  return {{QStringLiteral("kind"), QString::fromLatin1(kind)},
          {QStringLiteral("name"), QString::fromLatin1(name)},
          {QStringLiteral("type"), QString::fromLatin1(type)},
          {QStringLiteral("triangles"), QJsonArray()},
          {QStringLiteral("segments"), QJsonArray()},
          {QStringLiteral("points"), QJsonArray()},
          {QStringLiteral("anchors"), QJsonArray()},
          {QStringLiteral("arrows"), QJsonArray()}};
}

// A fixed support on the face x = 0 of a 10 mm cube, a pressure on its top
// face's triangle, a moment, a contact's side, and one broken glyph.
QJsonObject answer() {
  QJsonObject wall = glyph("support", "Wall", "fixed");
  wall.insert(QStringLiteral("triangles"), QJsonArray{0, 0, 0, 0, 10, 0, 0, 0, 10});
  wall.insert(QStringLiteral("anchors"),
              QJsonArray{QJsonObject{{QStringLiteral("at"), QJsonArray{0, 3, 3}},
                                     {QStringLiteral("normal"), QJsonArray{-1, 0, 0}}}});
  QJsonObject squeeze = glyph("load", "Squeeze", "pressure");
  squeeze.insert(QStringLiteral("hatched"), true);
  squeeze.insert(QStringLiteral("triangles"), QJsonArray{0, 0, 10, 10, 0, 10, 0, 10, 10});
  squeeze.insert(QStringLiteral("arrows"),
                 QJsonArray{QJsonObject{{QStringLiteral("at"), QJsonArray{3, 3, 10}},
                                        {QStringLiteral("direction"), QJsonArray{0, 0, -1}},
                                        {QStringLiteral("length"), 2.0},
                                        {QStringLiteral("double"), false}}});
  QJsonObject twist = glyph("load", "Twist", "moment");
  twist.insert(QStringLiteral("arrows"),
               QJsonArray{QJsonObject{{QStringLiteral("at"), QJsonArray{5, 5, 10}},
                                      {QStringLiteral("direction"), QJsonArray{0, 0, 2}},
                                      {QStringLiteral("length"), 2.0},
                                      {QStringLiteral("double"), true}}});
  QJsonObject glue = glyph("contact", "Glue", "bonded");
  glue.insert(QStringLiteral("side"), 1);
  glue.insert(QStringLiteral("triangles"), QJsonArray{10, 0, 0, 10, 10, 0, 10, 0, 10});
  QJsonObject broken = glyph("load", "Broken", "force");
  broken.insert(QStringLiteral("segments"), QJsonArray{0, 0, 0, 1});
  return {{QStringLiteral("study"), QStringLiteral("Bracket")},
          {QStringLiteral("glyphs"), QJsonArray{wall, squeeze, twist, glue, broken}}};
}

void readTests() {
  const GlyphSet set = GlyphSet::of(answer());
  CHECK(set.study == QStringLiteral("Bracket"));
  CHECK(set.glyphs.size() == 4);
  CHECK(set.glyphs[0].kind == StudyGlyph::Kind::Support);
  CHECK(set.glyphs[0].anchors.size() == 1);
  CHECK(set.glyphs[2].arrows.size() == 1);
  CHECK(set.glyphs[2].arrows[0].twin);
  // The direction made a unit vector.
  CHECK(std::abs(set.glyphs[2].arrows[0].direction[2] - 1.0f) < 1e-6f);
  CHECK(set.glyphs[3].kind == StudyGlyph::Kind::Contact);
  CHECK(set.glyphs[3].side == 1);
  CHECK(set.log() == QStringLiteral("Simulation glyphs: Bracket 1 support(s), 2 load(s), 1 contact side(s); 1 "
                                    "symbols, 2 arrows, 1 hatched face triangle(s)"));
  CHECK(GlyphSet().log() == QStringLiteral("Simulation glyphs: none"));
  // A fortieth of the places' box: the cube's diagonal over 40.
  CHECK(std::abs(set.symbolSize() - std::sqrt(300.0f) / 40.0f) < 1e-4f);

  // A beam's line (mitcad#4809): read as a member, counted only when
  // there is one, and drawn by the overlay, not as a symbol or an arrow.
  QJsonObject withMember = answer();
  QJsonArray glyphs = withMember.value(QStringLiteral("glyphs")).toArray();
  QJsonObject column = glyph("member", "Column", "beam");
  column.insert(QStringLiteral("segments"), QJsonArray{0, 0, 0, 0, 0, 10});
  glyphs.append(column);
  withMember.insert(QStringLiteral("glyphs"), glyphs);
  const GlyphSet members = GlyphSet::of(withMember);
  CHECK(members.glyphs.size() == 5);
  CHECK(members.glyphs[4].kind == StudyGlyph::Kind::Member);
  CHECK(members.glyphs[4].type == QStringLiteral("beam"));
  CHECK(members.glyphs[4].segments.size() == 6);
  CHECK(members.log() == QStringLiteral("Simulation glyphs: Bracket 1 support(s), 2 load(s), 1 contact side(s); 1 "
                                        "symbols, 2 arrows, 1 hatched face triangle(s), 1 member(s)"));
  const mitcad::simulate::GlyphLines plain = mitcad::simulate::glyphLines(set);
  const mitcad::simulate::GlyphLines withLine = mitcad::simulate::glyphLines(members);
  CHECK(withLine.support.size() == plain.support.size());
  CHECK(withLine.load.size() == plain.load.size());
}

// Elastic supports, point masses and a load's area (mitcad#6151).
void conditionTests() {
  QJsonObject rubber = glyph("support", "Rubber", "elastic");
  rubber.insert(QStringLiteral("anchors"),
                QJsonArray{QJsonObject{{QStringLiteral("at"), QJsonArray{0, 3, 3}},
                                       {QStringLiteral("normal"), QJsonArray{-1, 0, 0}}}});
  QJsonObject motor = glyph("load", "Motor", "point_mass");
  motor.insert(QStringLiteral("points"), QJsonArray{5, 5, 20});
  motor.insert(QStringLiteral("segments"), QJsonArray{5, 5, 20, 0, 0, 10, 5, 5, 20, 10, 10, 10});
  QJsonObject foot = glyph("load", "Foot", "force");
  foot.insert(QStringLiteral("triangles"), QJsonArray{0, 0, 10, 10, 0, 10, 0, 10, 10});
  const auto linesOf = [](const QJsonArray& glyphs) {
    return mitcad::simulate::glyphLines(GlyphSet::of(
        {{QStringLiteral("study"), QStringLiteral("Rack")}, {QStringLiteral("glyphs"), glyphs}}));
  };
  // The spring's six strokes and its bar's two.
  CHECK(linesOf({rubber}).support.size() == 8 * 6);
  CHECK(linesOf({rubber}).load.empty());
  // The mark's twelve edges and the two lines to the faces.
  CHECK(linesOf({motor}).load.size() == (12 + 2) * 6);
  // A force's faces are not hatched, its area is.
  CHECK(linesOf({foot}).load.empty());
  foot.insert(QStringLiteral("hatched"), true);
  CHECK(!linesOf({foot}).load.empty());
}

void lineTests() {
  const GlyphSet set = GlyphSet::of(answer());
  const mitcad::simulate::GlyphLines lines = mitcad::simulate::glyphLines(set);
  // The fixed support: three sides of the cone, its base's three and the
  // bar's two.
  CHECK(lines.support.size() == 8 * 6);
  // The cone's tip on the face, its base out of it (x < 0).
  CHECK(std::abs(lines.support[0]) < 1e-6f);
  CHECK(lines.support[3] < 0.0f);
  // The pressure's arrow (a shaft and four head lines) and its hatching,
  // then the moment's arrow (a shaft and two heads).
  const std::size_t pressureArrow = 5 * 6;
  const std::size_t moment = 9 * 6;
  CHECK(lines.load.size() > pressureArrow + moment);
  // The arrow's tail above the face, its tip on it.
  CHECK(std::abs(lines.load[2] - 12.0f) < 1e-5f);
  CHECK(std::abs(lines.load[5] - 10.0f) < 1e-5f);
  // Every hatch line on the pressure's triangle.
  for (std::size_t i = pressureArrow; i + 2 < lines.load.size() - moment; i += 3) {
    const float x = lines.load[i];
    const float y = lines.load[i + 1];
    const float z = lines.load[i + 2];
    CHECK(std::abs(z - 10.0f) < 1e-4f);
    CHECK(x > -1e-4f && y > -1e-4f && x + y < 10.0f + 1e-3f);
  }
}

// A rotation about a line along z (mitcad#6149): the axis, and an arc that
// turns about it by the right-hand rule and ends in a head.
void rotationTests() {
  QJsonObject spin = glyph("load", "Spin", "rotation");
  spin.insert(QStringLiteral("arrows"),
              QJsonArray{QJsonObject{{QStringLiteral("at"), QJsonArray{5, 5, 10}},
                                     {QStringLiteral("direction"), QJsonArray{0, 0, 1}},
                                     {QStringLiteral("length"), 10.0},
                                     {QStringLiteral("double"), true}}});
  const std::vector<float> lines =
      mitcad::simulate::glyphLines(GlyphSet::of({{QStringLiteral("study"), QStringLiteral("Wheel")},
                                                 {QStringLiteral("glyphs"), QJsonArray{spin}}}))
          .load;
  // The axis, the arc's eighteen lines and the head's four.
  CHECK(lines.size() == (1 + 18 + 4) * 6);
  if (lines.size() != (1 + 18 + 4) * 6) {
    return;
  }
  // The axis: along z through the place.
  CHECK(std::abs(lines[0] - 5.0f) < 1e-5f && std::abs(lines[1] - 5.0f) < 1e-5f);
  CHECK(std::abs(lines[3] - 5.0f) < 1e-5f && std::abs(lines[4] - 5.0f) < 1e-5f);
  CHECK(lines[5] > 10.0f && lines[2] < 10.0f);
  // The arc: as far from the axis everywhere, in its plane, each line
  // counterclockwise seen from the axis' end.
  for (std::size_t i = 6; i < 19 * 6; i += 6) {
    const float ax = lines[i] - 5.0f;
    const float ay = lines[i + 1] - 5.0f;
    const float bx = lines[i + 3] - 5.0f;
    const float by = lines[i + 4] - 5.0f;
    CHECK(std::abs(std::hypot(ax, ay) - 4.0f) < 1e-4f);
    CHECK(std::abs(lines[i + 2] - 10.0f) < 1e-4f);
    CHECK(ax * by - ay * bx > 0.0f);
  }
}

// The largest and the smallest of every third number from `first`.
float most(const std::vector<float>& xyz, std::size_t first) {
  float value = xyz.at(first);
  for (std::size_t i = first; i < xyz.size(); i += 3) {
    value = std::max(value, xyz[i]);
  }
  return value;
}
float least(const std::vector<float>& xyz, std::size_t first) {
  float value = xyz.at(first);
  for (std::size_t i = first; i < xyz.size(); i += 3) {
    value = std::min(value, xyz[i]);
  }
  return value;
}

// Shaded glyphs (mitcad#6728): cones, plates and arrows as triangles with a
// unit normal per point, and the lines that stay beside them.
void solidTests() {
  const GlyphSet set = GlyphSet::of(answer());
  const mitcad::simulate::GlyphSolids solids = mitcad::simulate::glyphSolids(set);
  for (const mitcad::simulate::GlyphSolid* solid : {&solids.support, &solids.load}) {
    CHECK(!solid->points.empty() && solid->points.size() % 9 == 0);
    CHECK(solid->normals.size() == solid->points.size());
    for (std::size_t i = 0; i + 2 < solid->normals.size(); i += 3) {
      const float size = std::sqrt(solid->normals[i] * solid->normals[i] +
                                   solid->normals[i + 1] * solid->normals[i + 1] +
                                   solid->normals[i + 2] * solid->normals[i + 2]);
      CHECK(std::abs(size - 1.0f) < 1e-4f);
    }
  }
  // The fixed support stands on its face x = 0 by its tip, out of the body,
  // its plate on top.
  const float size = set.symbolSize();
  CHECK(std::abs(most(solids.support.points, 0)) < 1e-4f);
  CHECK(std::abs(least(solids.support.points, 0) + 1.2f * size) < 1e-4f);
  // The arrows from their tails above the top to their tips on it.
  CHECK(std::abs(most(solids.load.points, 2) - 12.0f) < 1e-4f);
  CHECK(std::abs(least(solids.load.points, 2) - 8.0f) < 1e-4f);
  // Of the lines the pressure's hatching alone is left.
  const mitcad::simulate::GlyphLines plain = mitcad::simulate::glyphLines(set);
  const mitcad::simulate::GlyphLines beside = mitcad::simulate::glyphLines(set, true);
  CHECK(beside.support.empty());
  CHECK(!beside.load.empty());
  CHECK(beside.load.size() + (5 + 9) * 6 == plain.load.size());
}

// A shape in motion (mitcad#6728): each place between its rest and its
// deformed one, the symbols' size kept.
void motionTests() {
  const GlyphSet rest = GlyphSet::of(answer());
  GlyphSet moved = rest;
  for (StudyGlyph& glyph : moved.glyphs) {
    for (StudyGlyph::Anchor& anchor : glyph.anchors) {
      anchor.at[2] += 4.0f;
    }
    for (StudyGlyph::Arrow& arrow : glyph.arrows) {
      arrow.at[2] += 4.0f;
    }
    for (std::size_t i = 2; i < glyph.triangles.size(); i += 3) {
      glyph.triangles[i] += 4.0f;
    }
  }
  const GlyphSet half = moved.between(rest, 0.5f);
  CHECK(half.glyphs.size() == rest.glyphs.size());
  CHECK(std::abs(half.glyphs[0].anchors[0].at[2] - 5.0f) < 1e-5f);
  CHECK(std::abs(half.glyphs[1].arrows[0].at[2] - 12.0f) < 1e-5f);
  CHECK(std::abs(half.glyphs[1].triangles[2] - 12.0f) < 1e-5f);
  CHECK(std::abs(moved.between(rest, 0.0f).glyphs[0].anchors[0].at[2] - 3.0f) < 1e-5f);
  CHECK(std::abs(moved.between(rest, -1.0f).glyphs[0].anchors[0].at[2] + 1.0f) < 1e-5f);
  // Another set of glyphs is not mixed in.
  CHECK(std::abs(moved.between(GlyphSet(), 0.5f).glyphs[0].anchors[0].at[2] - 7.0f) < 1e-5f);
  // A size given stands, whatever the places.
  GlyphSet sized = rest;
  sized.size = 3.0f;
  CHECK(std::abs(sized.symbolSize() - 3.0f) < 1e-6f);
  CHECK(std::abs(sized.between(rest, 0.5f).symbolSize() - 3.0f) < 1e-6f);
}

} // namespace

int simulationGlyphsTests() {
  failures = 0;
  readTests();
  solidTests();
  motionTests();
  rotationTests();
  conditionTests();
  lineTests();
  return failures;
}
MITCAD_UNIT_TEST(simulationGlyphsTests);
