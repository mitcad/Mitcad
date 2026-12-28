// SPDX-License-Identifier: MIT
// Trim, Extend, Break, Split at Point and Offset of a 3D sketch without the
// view (mitcad#6979): the JSON each tool sends, with and without `preview`;
// a preview's paths, places and normal read back; the nearest place on a
// curve on the screen and where Trim's drag crosses it; one piece told from
// another; and the chain Offset takes from one pick (open, closed, stopped
// by a branch and by a construction curve).
#include "UnitTests.hpp"
#include "sketch/Sketch3dCut.hpp"

#include <cmath>
#include <cstdio>

#include <QJsonDocument>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch3d_cut.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

bool same(const Xyz& a, const Xyz& b, double tolerance = 1e-9) {
  return std::abs(a[0] - b[0]) <= tolerance && std::abs(a[1] - b[1]) <= tolerance &&
         std::abs(a[2] - b[2]) <= tolerance;
}

QJsonObject json(const char* text) { return QJsonDocument::fromJson(QByteArray(text)).object(); }

// The command as its JSON text (a raw string is no macro argument on every
// compiler).
void sends(const QJsonObject& command, const char* text, int line) {
  check(command == json(text), "the command's JSON", line);
}

const QString kSketch = QStringLiteral("F2");

void commandTests() {
  const CurvePick3 pick{QStringLiteral("c3"), {10.0, 0.5, -2.0}};
  const CurvePick3 other{QStringLiteral("c5"), {1.0, 2.0, 3.0}};
  sends(trimCommand(kSketch, {pick}),
        R"({"cmd": "sketch3d.trim", "sketch": "F2", "curve": "c3", "at": [10, 0.5, -2]})", __LINE__);
  sends(trimCommand(kSketch, {pick}, true),
        R"({"cmd": "sketch3d.trim", "sketch": "F2", "curve": "c3", "at": [10, 0.5, -2], "preview": true})", __LINE__);
  sends(trimCommand(kSketch, {pick, other}),
        R"({"cmd": "sketch3d.trim", "sketch": "F2", "pieces": [
             {"curve": "c3", "at": [10, 0.5, -2]}, {"curve": "c5", "at": [1, 2, 3]}]})", __LINE__);
  sends(extendCommand(kSketch, pick),
        R"({"cmd": "sketch3d.extend", "sketch": "F2", "curve": "c3", "at": [10, 0.5, -2]})", __LINE__);
  const QJsonObject plane = json(R"({"construction": "F3"})");
  sends(extendCommand(kSketch, pick, plane, true),
        R"({"cmd": "sketch3d.extend", "sketch": "F2", "curve": "c3", "at": [10, 0.5, -2],
             "to": {"construction": "F3"}, "preview": true})", __LINE__);
  sends(breakCommand(kSketch, pick, false),
        R"({"cmd": "sketch3d.break", "sketch": "F2", "curve": "c3", "at": [10, 0.5, -2],
             "mode": "crossings"})", __LINE__);
  sends(breakCommand(kSketch, pick, true, true),
        R"({"cmd": "sketch3d.break", "sketch": "F2", "curve": "c3", "at": [10, 0.5, -2],
             "mode": "point", "preview": true})", __LINE__);
  sends(breakAtPointCommand(kSketch, QStringLiteral("c3"), QStringLiteral("p7")),
        R"({"cmd": "sketch3d.break", "sketch": "F2", "curve": "c3", "at": "p7", "mode": "point"})", __LINE__);
  const QStringList chain{QStringLiteral("c3"), QStringLiteral("c5")};
  sends(offsetCommand(kSketch, chain, 2.5, std::nullopt, false),
        R"({"cmd": "sketch3d.offset", "sketch": "F2", "curves": ["c3", "c5"], "distance": 2.5,
             "corners": "sharp"})", __LINE__);
  sends(offsetCommand(kSketch, chain, QStringLiteral("wall * 2"), Xyz{4.0, 5.0, 6.0}, true, true),
        R"({"cmd": "sketch3d.offset", "sketch": "F2", "curves": ["c3", "c5"], "distance": "wall * 2",
             "toward": [4, 5, 6], "corners": "round", "preview": true})", __LINE__);
}

void previewTests() {
  const auto paths = previewPaths(json(R"({"paths": [[[0, 0, 0], [1, 2, 3]], [[4, 5, 6]]]})"));
  CHECK(paths.size() == 2 && paths[0].size() == 2 && same(paths[0][1], {1.0, 2.0, 3.0}));
  CHECK(paths.size() == 2 && paths[1].size() == 1 && same(paths[1][0], {4.0, 5.0, 6.0}));
  const auto places = previewPlaces(json(R"({"places": [[1, 0, 0], [2, 0, 0]]})"));
  CHECK(places.size() == 2 && same(places[1], {2.0, 0.0, 0.0}));
  const auto normal = previewNormal(json(R"({"paths": [], "normal": [0, 0, 2]})"));
  CHECK(normal && same(*normal, {0.0, 0.0, 1.0}));
  CHECK(!previewNormal(QJsonObject()) && previewPaths(QJsonObject()).empty());
}

// The view from above: X to the right, Y up.
QPointF fromAbove(const Xyz& at) { return QPointF(at[0], -at[1]); }

void screenTests() {
  // A bent path at height 7: the place keeps its height.
  const Path3 path{{0.0, 0.0, 7.0}, {20.0, 0.0, 7.0}, {20.0, 10.0, 9.0}};
  const ScreenPlace place = nearestOnScreen(path, QPointF(23.0, -5.0), fromAbove);
  CHECK(same(place.at, {20.0, 5.0, 8.0}) && std::abs(place.pixels - 3.0) <= 1e-9);
  CHECK(nearestOnScreen({}, QPointF(), fromAbove).pixels > 1e200);
  // The pointer's way across both of its lines, in their order on the way.
  const auto across = screenCrossings(path, QPointF(10.0, 10.0), QPointF(30.0, -10.0), fromAbove);
  CHECK(across.size() == 2);
  if (across.size() == 2) {
    CHECK(std::abs(across[0].first - 0.5) <= 1e-9 && std::abs(across[1].first - 0.5) <= 1e-9);
    CHECK(same(across[0].second, {20.0, 0.0, 7.0}));
  }
  const auto one = screenCrossings(path, QPointF(5.0, 5.0), QPointF(5.0, -5.0), fromAbove);
  CHECK(one.size() == 1 && same(one.front().second, {5.0, 0.0, 7.0}));
  CHECK(screenCrossings(path, QPointF(5.0, 5.0), QPointF(5.0, 1.0), fromAbove).empty());
}

void pieceTests() {
  const Path3 upper{{10.0, 0.0, 0.0}, {0.0, 10.0, 0.0}, {-10.0, 0.0, 0.0}};
  const Path3 lower{{10.0, 0.0, 0.0}, {0.0, -10.0, 0.0}, {-10.0, 0.0, 0.0}};
  CHECK(samePiece(upper, upper));
  CHECK(!samePiece(upper, lower)); // a circle's halves share their ends
  CHECK(!samePiece({}, {}));
}

void chainTests() {
  const auto line = [](const char* id, const Xyz& a, const Xyz& b, bool construction = false) {
    return CurvePath3{QString::fromLatin1(id), {a, b}, construction};
  };
  const std::vector<CurvePath3> open{
      line("c1", {0.0, 0.0, 0.0}, {10.0, 0.0, 0.0}),
      line("c2", {10.0, 10.0, 0.0}, {10.0, 0.0, 0.0}), // drawn toward c1
      line("c3", {10.0, 10.0, 0.0}, {10.0, 10.0, 10.0}),
      line("c4", {50.0, 0.0, 0.0}, {60.0, 0.0, 0.0}),
      line("c5", {0.0, 0.0, 0.0}, {-10.0, 0.0, 0.0}, true),
  };
  const QStringList all{QStringLiteral("c1"), QStringLiteral("c2"), QStringLiteral("c3")};
  CHECK(joinedChain(open, QStringLiteral("c1")) == all);
  CHECK(joinedChain(open, QStringLiteral("c2")) == all);
  CHECK(joinedChain(open, QStringLiteral("c4")) == QStringList{QStringLiteral("c4")});
  CHECK(joinedChain(open, QStringLiteral("c5")) == QStringList{QStringLiteral("c5")});
  // A third curve at a joint: the chain stops there.
  std::vector<CurvePath3> branched = open;
  branched.push_back(line("c6", {10.0, 0.0, 0.0}, {20.0, 0.0, 0.0}));
  CHECK(joinedChain(branched, QStringLiteral("c1")) == QStringList{QStringLiteral("c1")});
  const QStringList past{QStringLiteral("c2"), QStringLiteral("c3")};
  CHECK(joinedChain(branched, QStringLiteral("c3")) == past);
  // Round and back.
  const std::vector<CurvePath3> ring{
      line("c1", {0.0, 0.0, 0.0}, {10.0, 0.0, 0.0}),
      line("c2", {10.0, 0.0, 0.0}, {0.0, 10.0, 0.0}),
      line("c3", {0.0, 10.0, 0.0}, {0.0, 0.0, 0.0}),
  };
  CHECK(joinedChain(ring, QStringLiteral("c2")) == all);
  CHECK(std::abs(distanceToPaths({ring[0].points, ring[1].points}, {5.0, -3.0, 4.0}) - 5.0) <= 1e-9);
}

} // namespace

int sketch3dCutTests() {
  failures = 0;
  commandTests();
  previewTests();
  screenTests();
  pieceTests();
  chainTests();
  return failures;
}
MITCAD_UNIT_TEST(sketch3dCutTests);
