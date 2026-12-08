// SPDX-License-Identifier: MIT
// Trim's and Break's previewed piece (mitcad#3681, cloud report #1325): the
// piece the tools mark around a pick is the piece the model removes or
// splits off. Each case of the model's list
// (core/sketch/src/trim_pieces_3681.json, which the model's test
// trim_pieces_3681_tests.rs runs through sketch.trim and sketch.break) is
// built as the sketch query gives it, and trimRange must find the same
// piece: cut by the curves crossing it and the sketch points lying on it,
// not by its own points, nor at an open curve's own ends.
#include "UnitTests.hpp"
#include "sketch/SketchModel.hpp"
#include "sketch/TrimPiece.hpp"

#include <cmath>
#include <cstdio>
#include <vector>

#include <QFile>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>

// The cases' file, which app/tests/unit/sketch_trim_piece.cmake gives;
// without it the test fails at its first check.
#ifndef MITCAD_TEST_TRIM_PIECES
#define MITCAD_TEST_TRIM_PIECES ""
#endif

namespace {

int failures = 0;

void check(bool condition, const QString& what, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_trim_piece.cpp:%d: check failed: %s\n", line, qPrintable(what));
    ++failures;
  }
}

#define CHECK(expr, what)                                                                                             \
  check((expr), QString::fromLatin1(#expr) + QStringLiteral(" (") + (what) + QStringLiteral(")"), __LINE__)

using namespace mitcad::sketch;

V2 xy(const QJsonValue& value) {
  const QJsonArray a = value.toArray();
  return V2{a.at(0).toDouble(), a.at(1).toDouble()};
}

struct Case {
  QString name;
  std::vector<PointData> points;
  std::vector<CurveData> curves;
  QString curve;
  V2 at;
  bool whole = false;
  V2 from, to;
};

// A case's curve as the sketch query describes it.
CurveData curveOf(const QJsonObject& json, const QHash<QString, V2>& at) {
  CurveData c;
  c.id = json.value(QStringLiteral("id")).toString();
  c.type = json.value(QStringLiteral("type")).toString();
  const auto point = [&json](const char* key) { return json.value(QLatin1String(key)).toString(); };
  if (c.type == QStringLiteral("line")) {
    c.start = point("start");
    c.end = point("end");
    c.points = {c.start, c.end};
    c.curve = Curve2::line(at.value(c.start), at.value(c.end));
  } else if (c.type == QStringLiteral("circle")) {
    c.center = point("center");
    c.points = {c.center};
    c.curve = Curve2::circle(at.value(c.center), json.value(QStringLiteral("radius")).toDouble());
  } else if (c.type == QStringLiteral("arc")) {
    c.center = point("center");
    c.start = point("start");
    c.end = point("end");
    c.points = {c.center, c.start, c.end};
    const V2 center = at.value(c.center);
    c.curve = Curve2::arc(center, dist(at.value(c.start), center), angleOf(at.value(c.start) - center),
                          angleOf(at.value(c.end) - center));
  } else if (c.type == QStringLiteral("ellipse")) {
    c.center = point("center");
    const QString major = point("major");
    c.points = {c.center, major};
    const V2 center = at.value(c.center);
    c.curve.type = Curve2::Type::Ellipse;
    c.curve.center = center;
    c.curve.radius = dist(at.value(major), center);
    c.curve.minor = json.value(QStringLiteral("minor_radius")).toDouble();
    c.curve.rotation = angleOf(at.value(major) - center);
  }
  return c;
}

std::vector<Case> readCases() {
  std::vector<Case> cases;
  QFile file(QStringLiteral(MITCAD_TEST_TRIM_PIECES));
  if (!file.open(QIODevice::ReadOnly)) {
    check(false, QStringLiteral("the cases are read from ") + file.fileName(), __LINE__);
    return cases;
  }
  const QJsonArray list = QJsonDocument::fromJson(file.readAll()).object().value(QStringLiteral("cases")).toArray();
  for (const QJsonValue& value : list) {
    const QJsonObject json = value.toObject();
    Case c;
    c.name = json.value(QStringLiteral("name")).toString();
    QHash<QString, V2> at;
    const QJsonObject points = json.value(QStringLiteral("points")).toObject();
    for (auto it = points.begin(); it != points.end(); ++it) {
      PointData p;
      p.id = it.key();
      p.at = xy(it.value());
      at.insert(p.id, p.at);
      c.points.push_back(p);
    }
    for (const QJsonValue& curve : json.value(QStringLiteral("curves")).toArray()) {
      c.curves.push_back(curveOf(curve.toObject(), at));
    }
    c.curve = json.value(QStringLiteral("curve")).toString();
    c.at = xy(json.value(QStringLiteral("at")));
    const QJsonValue piece = json.value(QStringLiteral("piece"));
    c.whole = piece.isString();
    if (!c.whole) {
      c.from = xy(piece.toArray().at(0));
      c.to = xy(piece.toArray().at(1));
    }
    cases.push_back(c);
  }
  return cases;
}

void sharedCaseTests() {
  const std::vector<Case> cases = readCases();
  CHECK(cases.size() >= 10, QStringLiteral("the model's cases"));
  for (const Case& k : cases) {
    const CurveData* c = nullptr;
    for (const CurveData& curve : k.curves) {
      if (curve.id == k.curve) {
        c = &curve;
      }
    }
    CHECK(c != nullptr, k.name);
    if (c == nullptr) {
      continue;
    }
    const PieceRange range = trimRange(k.curves, k.points, *c, k.at);
    if (k.whole) {
      CHECK(std::abs(range.lo - c->curve.t0()) <= 1e-9 && std::abs(range.hi - c->curve.t1()) <= 1e-9, k.name);
      continue;
    }
    const V2 from = c->curve.at(range.wrapped(c->curve, range.lo));
    const V2 to = c->curve.at(range.wrapped(c->curve, range.hi));
    CHECK(dist(from, k.from) <= 1e-6 && dist(to, k.to) <= 1e-6,
          k.name + QStringLiteral(": (%1, %2) to (%3, %4)").arg(from.x).arg(from.y).arg(to.x).arg(to.y));
  }
}

// A point a little off the curve, beyond the tolerance of the sketch's
// size, does not cut it; one within it does.
void toleranceTests() {
  std::vector<PointData> points(3);
  points[0].id = QStringLiteral("p1");
  points[0].at = V2{0.0, 0.0};
  points[1].id = QStringLiteral("p2");
  points[1].at = V2{100.0, 0.0};
  points[2].id = QStringLiteral("p3");
  CurveData line;
  line.id = QStringLiteral("c1");
  line.type = QStringLiteral("line");
  line.start = QStringLiteral("p1");
  line.end = QStringLiteral("p2");
  line.points = {line.start, line.end};
  line.curve = Curve2::line(points[0].at, points[1].at);
  const std::vector<CurveData> curves{line};
  CHECK(std::abs(sketchSize(curves) - 100.0) <= 1e-9, QStringLiteral("the size of a 100 mm line"));
  points[2].at = V2{40.0, 2e-4};
  CHECK(trimRange(curves, points, line, V2{70.0, 0.0}).lo == line.curve.t0(), QStringLiteral("2e-4 mm off"));
  points[2].at = V2{40.0, 5e-5};
  CHECK(std::abs(trimRange(curves, points, line, V2{70.0, 0.0}).lo - 0.4) <= 1e-9, QStringLiteral("5e-5 mm off"));
}

} // namespace

int sketchTrimPieceTests() {
  failures = 0;
  sharedCaseTests();
  toleranceTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchTrimPieceTests);
