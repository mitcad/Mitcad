// SPDX-License-Identifier: MIT
// Simulate's moves, readouts, pace and graphics (mitcad#3629,
// cam/CamToolpaths.hpp): a rapid, a line and an arc each one move however
// many places draw them, a lathe's arc drawn as lines one move by its
// source moves; Next Move to the end of the move from part way along an
// arc, across operations and at the last move; the feeds and the
// program's coordinates of a sub-spindle's places; Play's pace at the six
// rates; the spindle speed at constant surface speed; the estimated run
// time of a known feed, partial with a failed operation; the spindle
// nose's lines.
#include "UnitTests.hpp"
#include "cam/CamToolpaths.hpp"

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <optional>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_simulate_moves.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::cam::PlaybackPoint;
using mitcad::cam::Point3;

bool closeTo(double a, double b, double tolerance = 1e-6) { return std::abs(a - b) < tolerance; }

QJsonArray xyz(double x, double y, double z) { return QJsonArray{x, y, z}; }

QJsonObject rapid(double x, double y, double z) {
  return {{QStringLiteral("kind"), QStringLiteral("rapid")}, {QStringLiteral("to"), xyz(x, y, z)}};
}

QJsonObject line(double x, double y, double z, double feed) {
  return {{QStringLiteral("kind"), QStringLiteral("line")}, {QStringLiteral("to"), xyz(x, y, z)},
          {QStringLiteral("feed"), feed}};
}

QJsonObject arc(double x, double y, double z, double cx, double cy, bool ccw, double feed) {
  return {{QStringLiteral("kind"), QStringLiteral("arc")}, {QStringLiteral("to"), xyz(x, y, z)},
          {QStringLiteral("center"), QJsonArray{cx, cy}}, {QStringLiteral("ccw"), ccw},
          {QStringLiteral("feed"), feed}};
}

QJsonObject operation(const QJsonArray& moves) {
  return {{QStringLiteral("toolpath"), QJsonObject{{QStringLiteral("moves"), moves}}}};
}

mitcad::cam::WorkFrame frame() {
  return mitcad::cam::WorkFrame::of({{QStringLiteral("origin"), xyz(0, 0, 0)},
                                     {QStringLiteral("x"), xyz(1, 0, 0)},
                                     {QStringLiteral("y"), xyz(0, 1, 0)},
                                     {QStringLiteral("z"), xyz(0, 0, 1)}});
}

// Two milling operations: a rapid, a line and a half turn; a rapid and a
// line. Each move one, the arc too.
void millingMovesTests() {
  std::vector<PlaybackPoint> points;
  std::optional<Point3> at;
  const int first = mitcad::cam::appendPlayback(
      operation({rapid(0, 0, 5), line(0, 0, -1, 300), arc(10, 0, -1, 5, 0, true, 1200)}), frame(), 0, at, points);
  const int second =
      mitcad::cam::appendPlayback(operation({rapid(20, 0, 5), line(20, 0, -1, 300)}), frame(), 1, at, points);
  CHECK(first == 3);
  CHECK(second == 2);
  // The start, the plunge, the half turn's 36 places; the rapid, the line.
  CHECK(points.size() == 40);
  if (points.size() != 40) {
    return;
  }
  // The feeds: none on a rapid, the move's on the places it brings the
  // tool to; the program's coordinates the drawn ones on a mill.
  CHECK(!points.at(0).feed);
  CHECK(points.at(1).feed && closeTo(*points.at(1).feed, 300));
  CHECK(points.at(10).feed && closeTo(*points.at(10).feed, 1200));
  CHECK(points.at(37).feed && closeTo(*points.at(37).feed, 1200));
  CHECK(!points.at(38).feed);
  CHECK(closeTo(points.at(37).program[0], 10) && closeTo(points.at(37).program[2], -1));
  CHECK(points.at(10).move == 2 && points.at(37).move == 2 && points.at(38).operation == 1);

  const std::vector<int> ends = mitcad::cam::moveEnds(points);
  CHECK((ends == std::vector<int>{0, 1, 37, 38, 39}));
  const int last = static_cast<int>(points.size()) - 1;
  using mitcad::cam::nextMoveEnd;
  // The rapid, the line, the arc in one step each.
  CHECK(nextMoveEnd(ends, 0, last) == 1);
  CHECK(nextMoveEnd(ends, 1, last) == 37);
  // Part way along the arc: its end.
  CHECK(nextMoveEnd(ends, 10, last) == 37);
  // Across the operations: the next one's rapid.
  CHECK(nextMoveEnd(ends, 37, last) == 38);
  // The last move, and at the end: the end.
  CHECK(nextMoveEnd(ends, 38, last) == 39);
  CHECK(nextMoveEnd(ends, 39, last) == 39);
  CHECK(nextMoveEnd({}, 5, last) == last);
}

// A lathe operation on the sub-spindle as cam_toolpaths gives it: an arc
// drawn as three lines (source move 1), the moves turned round onto the
// part where it was (Z at the part's back -30 turned round, Y turned
// round), feeds per revolution.
void latheMovesTests() {
  QJsonObject op = operation({rapid(20, 0, -32), line(19, 0, -30, 0.1), line(18.5, 0, -29.5, 0.1),
                              line(18, 0, -29, 0.1)});
  op.insert(QStringLiteral("source_moves"), QJsonArray{0, 1, 1, 1});
  op.insert(QStringLiteral("work_toolpath"),
            QJsonObject{{QStringLiteral("moves"), QJsonArray{rapid(20, 0, 2), line(19, 0, 0, 0.1),
                                                             line(18.5, 0, -0.5, 0.1), line(18, 0, -1, 0.1)}}});
  std::vector<PlaybackPoint> points;
  std::optional<Point3> at;
  const int moves = mitcad::cam::appendPlayback(op, frame(), 0, at, points);
  CHECK(moves == 2);
  CHECK(points.size() == 4);
  if (points.size() != 4) {
    return;
  }
  CHECK(points.at(0).move == 0 && points.at(1).move == 1 && points.at(3).move == 1);
  // The program's coordinates: the sub-spindle's, not the drawn ones.
  CHECK(closeTo(points.at(0).program[2], 2) && closeTo(points.at(0).at[2], -32));
  CHECK(closeTo(points.at(3).program[0], 18) && closeTo(points.at(3).program[2], -1));
  CHECK(points.at(2).feed && closeTo(*points.at(2).feed, 0.1));
  // Next Move: the start, then the whole arc.
  const std::vector<int> ends = mitcad::cam::moveEnds(points);
  CHECK((ends == std::vector<int>{0, 3}));
  CHECK(mitcad::cam::nextMoveEnd(ends, 0, 3) == 3);
  CHECK(mitcad::cam::nextMoveEnd(ends, 1, 3) == 3);
  // Without its source moves (or with a count that does not fit) each
  // drawn move is one.
  op.insert(QStringLiteral("source_moves"), QJsonArray{0, 1});
  std::vector<PlaybackPoint> own;
  std::optional<Point3> from;
  CHECK(mitcad::cam::appendPlayback(op, frame(), 0, from, own) == 4);
}

// Play's pace: at 1× the step of before (a 660th of the places, one at
// the least), each rate its share; slow rates move a place every few
// steps; the steps from start to end fewer as the rate grows.
void paceTests() {
  using mitcad::cam::playbackAdvance;
  const std::vector<double>& rates = mitcad::cam::playbackRates();
  CHECK((rates == std::vector<double>{0.1, 0.5, 1.0, 2.0, 5.0, 10.0}));
  double carry = 0.0;
  CHECK(playbackAdvance(6600, 1.0, carry) == 10 && closeTo(carry, 0));
  CHECK(playbackAdvance(6600, 0.5, carry) == 5);
  CHECK(playbackAdvance(6600, 10.0, carry) == 100);
  carry = 0.0;
  CHECK(playbackAdvance(6600, 0.1, carry) == 1 && closeTo(carry, 0));
  carry = 0.0;
  int moved = 0;
  for (int k = 0; k < 10; ++k) {
    moved += playbackAdvance(100, 0.1, carry);
  }
  CHECK(moved == 1);
  int previous = -1;
  for (const double rate : rates) {
    // The steps to play 2000 places through.
    double left = 0.0;
    int at = 0;
    int steps = 0;
    while (at < 1999 && steps < 100000) {
      at += playbackAdvance(2000, rate, left);
      ++steps;
    }
    CHECK(at >= 1999);
    CHECK(previous < 0 || steps < previous);
    previous = steps;
  }
}

void spindleTests() {
  const QJsonObject css{{QStringLiteral("kind"), QStringLiteral("css")},
                        {QStringLiteral("surface_speed"), 200.0},
                        {QStringLiteral("max_rpm"), 3000.0}};
  const std::optional<double> at20 = mitcad::cam::latheSpindleRpm(css, 20.0);
  CHECK(at20 && closeTo(*at20, 200000.0 / (3.14159265358979323846 * 40.0), 1e-6));
  // Near the axis: the limit.
  CHECK(closeTo(mitcad::cam::latheSpindleRpm(css, 5.0).value_or(0), 3000));
  CHECK(closeTo(mitcad::cam::latheSpindleRpm(css, 0.0).value_or(0), 3000));
  const QJsonObject rpm{{QStringLiteral("kind"), QStringLiteral("rpm")}, {QStringLiteral("rpm"), 800.0}};
  CHECK(closeTo(mitcad::cam::latheSpindleRpm(rpm, 12.0).value_or(0), 800));
  CHECK(!mitcad::cam::latheSpindleRpm(QJsonObject(), 12.0));
}

// The known feed: a 100 mm line at 1000 mm/min and a 50 mm one at 500
// take 0.1 and 0.1 minutes; the estimate their sum whatever the playback's
// pace; a failed operation makes it partial.
void runTimeTests() {
  QJsonObject cut = operation({rapid(0, 0, 0), line(100, 0, 0, 1000)});
  cut.insert(QStringLiteral("duration"), 0.1);
  QJsonObject other = operation({rapid(0, 0, 0), line(50, 0, 0, 500)});
  other.insert(QStringLiteral("duration"), 0.1);
  const QJsonObject failed{{QStringLiteral("name"), QStringLiteral("Pocket 1")},
                           {QStringLiteral("error"), QStringLiteral("no outline")}};
  const QJsonObject suppressed{{QStringLiteral("name"), QStringLiteral("Drill 1")}};
  const mitcad::cam::RunTime whole = mitcad::cam::runTimeOf({cut, other, suppressed});
  CHECK(closeTo(whole.minutes, 0.2) && !whole.partial);
  const mitcad::cam::RunTime partial = mitcad::cam::runTimeOf({cut, failed});
  CHECK(closeTo(partial.minutes, 0.1) && partial.partial);
}

void spindleNoseTests() {
  const std::vector<float> lines = mitcad::cam::spindleNoseLines({1, 2, 3}, {0, 0, 1}, 25.0, 50.0, 80.0);
  // Two circles of 24 and four lines.
  CHECK(lines.size() == static_cast<std::size_t>((48 + 4) * 6));
  bool bottom = true;
  for (std::size_t k = 0; k + 5 < 24 * 6; k += 6) {
    bottom = bottom && closeTo(lines.at(k + 2), 28.0, 1e-4) &&
             closeTo(std::hypot(lines.at(k) - 1.0, lines.at(k + 1) - 2.0), 25.0, 1e-3);
  }
  CHECK(bottom);
  CHECK(!lines.empty() && closeTo(lines.at(24 * 6 + 2), 108.0, 1e-4));
  CHECK(mitcad::cam::spindleNoseLines({0, 0, 0}, {0, 0, 1}, 25.0, 0.0, 80.0).empty());
}

} // namespace

int camSimulateMovesTests() {
  failures = 0;
  millingMovesTests();
  latheMovesTests();
  paceTests();
  spindleTests();
  runTimeTests();
  spindleNoseTests();
  return failures;
}
MITCAD_UNIT_TEST(camSimulateMovesTests);
