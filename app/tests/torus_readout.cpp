// SPDX-License-Identifier: MIT
// A toroidal face's ring on the selection card (mitcad#3101): the measure
// query's `torus` shown as Inner diameter, Outer diameter and Tube radius
// in the design's unit, no inner diameter for a ring without an opening,
// and a circular edge's or cylindrical face's Radius and Diameter as before.
#include "UnitTests.hpp"
#include "framework/Selection.hpp"

#include <cstdio>

#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "torus_readout.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// A ring torus of 25 mm major radius and 5 mm tube radius, as the measure
// query answers its face.
QJsonObject ringFace() {
  const QJsonObject torus{{QStringLiteral("major_radius"), 25.0},
                          {QStringLiteral("tube_radius"), 5.0},
                          {QStringLiteral("inner_diameter"), 40.0},
                          {QStringLiteral("outer_diameter"), 60.0}};
  return QJsonObject{{QStringLiteral("kind"), QStringLiteral("face")},
                     {QStringLiteral("area"), 4934.802200544679},
                     {QStringLiteral("torus"), torus}};
}

} // namespace

int torusReadoutTests() {
  const QString metric = mitcad::selectionMeasurementText(ringFace(), QStringLiteral("mm"));
  CHECK(metric.contains(QStringLiteral("Inner diameter: <b>40 mm</b>")));
  CHECK(metric.contains(QStringLiteral("Outer diameter: <b>60 mm</b>")));
  CHECK(metric.contains(QStringLiteral("Tube radius: <b>5 mm</b>")));
  CHECK(metric.contains(QStringLiteral("Area: <b>4934.8 mm²</b>")));
  // A face is not a circle: no plain Radius or Diameter.
  CHECK(!metric.contains(QStringLiteral("<br>Radius:")));
  CHECK(!metric.contains(QStringLiteral("<br>Diameter:")));
  CHECK(!metric.startsWith(QStringLiteral("Radius:")));
  CHECK(!metric.startsWith(QStringLiteral("Diameter:")));
  // Inner, outer, then the tube's radius.
  CHECK(metric.indexOf(QStringLiteral("Inner diameter")) < metric.indexOf(QStringLiteral("Outer diameter")));
  CHECK(metric.indexOf(QStringLiteral("Outer diameter")) < metric.indexOf(QStringLiteral("Tube radius")));

  // In an inch design: 40 mm is 1.5748 in, 60 mm 2.3622 in, 5 mm 0.19685 in.
  const QString inches = mitcad::selectionMeasurementText(ringFace(), QStringLiteral("in"));
  CHECK(inches.contains(QStringLiteral("Inner diameter: <b>1.5748 in</b>")));
  CHECK(inches.contains(QStringLiteral("Outer diameter: <b>2.3622 in</b>")));
  CHECK(inches.contains(QStringLiteral("Tube radius: <b>0.19685 in</b>")));
  CHECK(!inches.contains(QStringLiteral("mm")));

  // A ring without an opening: no inner diameter.
  QJsonObject closed = ringFace();
  closed.insert(QStringLiteral("torus"), QJsonObject{{QStringLiteral("major_radius"), 5.0},
                                                     {QStringLiteral("tube_radius"), 5.0},
                                                     {QStringLiteral("outer_diameter"), 20.0}});
  const QString horn = mitcad::selectionMeasurementText(closed, QStringLiteral("mm"));
  CHECK(!horn.contains(QStringLiteral("Inner diameter")));
  CHECK(horn.contains(QStringLiteral("Outer diameter: <b>20 mm</b>")));
  CHECK(horn.contains(QStringLiteral("Tube radius: <b>5 mm</b>")));

  // A circular edge and a cylindrical face as before: Radius and Diameter,
  // no ring.
  const QJsonObject rim{{QStringLiteral("length"), 31.41592653589793},
                        {QStringLiteral("circle"), QJsonObject{{QStringLiteral("radius"), 5.0}}}};
  const QString edge = mitcad::selectionMeasurementText(rim, QStringLiteral("mm"));
  CHECK(edge.contains(QStringLiteral("Radius: <b>5 mm</b>")));
  CHECK(edge.contains(QStringLiteral("Diameter: <b>10 mm</b>")));
  CHECK(!edge.contains(QStringLiteral("Inner diameter")));
  CHECK(!edge.contains(QStringLiteral("Tube radius")));
  const QJsonObject side{{QStringLiteral("area"), 628.3185307179587},
                         {QStringLiteral("circle"), QJsonObject{{QStringLiteral("radius"), 5.0}}}};
  const QString cylinder = mitcad::selectionMeasurementText(side, QStringLiteral("mm"));
  CHECK(cylinder.contains(QStringLiteral("Diameter: <b>10 mm</b>")));
  CHECK(!cylinder.contains(QStringLiteral("Outer diameter")));
  return failures;
}
MITCAD_UNIT_TEST(torusReadoutTests);
