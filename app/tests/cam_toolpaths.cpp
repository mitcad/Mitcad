// SPDX-License-Identifier: MIT
// Toolpaths in the 3D view (mitcad#1013, cam/CamToolpaths.hpp): the work
// frame placing work coordinates in the design, the moves sorted into
// rapids, cuts and entries (a plunge, a ramp, a helix), arcs drawn in
// steps with their sweep and direction, the tool's places for Simulate,
// the lines kept between Generates (mitcad#6622: only what changed is read)
// and the log lines the UI tests read.
#include "UnitTests.hpp"
#include "cam/CamToolpaths.hpp"

#include <cmath>
#include <cstdio>
#include <stdexcept>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_toolpaths.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::cam::Point3;

bool same(double a, double b) { return std::abs(a - b) < 1e-6; }

bool same(const Point3& a, const Point3& b) { return same(a[0], b[0]) && same(a[1], b[1]) && same(a[2], b[2]); }

QJsonArray xyz(double x, double y, double z) { return QJsonArray{x, y, z}; }

QJsonObject rapid(double x, double y, double z) {
  return {{QStringLiteral("kind"), QStringLiteral("rapid")}, {QStringLiteral("to"), xyz(x, y, z)}};
}

QJsonObject line(double x, double y, double z) {
  return {{QStringLiteral("kind"), QStringLiteral("line")}, {QStringLiteral("to"), xyz(x, y, z)},
          {QStringLiteral("feed"), 1200}};
}

QJsonObject arc(double x, double y, double z, double cx, double cy, bool ccw) {
  return {{QStringLiteral("kind"), QStringLiteral("arc")}, {QStringLiteral("to"), xyz(x, y, z)},
          {QStringLiteral("center"), QJsonArray{cx, cy}}, {QStringLiteral("ccw"), ccw},
          {QStringLiteral("feed"), 1200}};
}

// The frame of a setup whose work zero is at (10, 20, 30) with its X along
// the design's Y and its Y along the design's -X (turned a quarter about Z).
mitcad::cam::WorkFrame turned() {
  return mitcad::cam::WorkFrame::of({{QStringLiteral("origin"), xyz(10, 20, 30)},
                                     {QStringLiteral("x"), xyz(0, 1, 0)},
                                     {QStringLiteral("y"), xyz(-1, 0, 0)},
                                     {QStringLiteral("z"), xyz(0, 0, 1)}});
}

void frameTests() {
  const mitcad::cam::WorkFrame frame = turned();
  CHECK(frame.valid);
  CHECK(same(frame.toModel({0, 0, 0}), {10, 20, 30}));
  CHECK(same(frame.toModel({5, 0, 0}), {10, 25, 30}));
  CHECK(same(frame.toModel({0, 5, -2}), {5, 20, 28}));
  // A frame the model could not find draws nothing in its place.
  CHECK(!mitcad::cam::WorkFrame::of({{QStringLiteral("error"), QStringLiteral("no stock")}}).valid);
  CHECK(!mitcad::cam::WorkFrame::of({}).valid);
}

void styleTests() {
  using mitcad::cam::MoveStyle;
  using mitcad::cam::styleOf;
  CHECK(styleOf(QStringLiteral("rapid"), {0, 0, 5}, {0, 0, -5}) == MoveStyle::Rapid);
  CHECK(styleOf(QStringLiteral("line"), {0, 0, 5}, {0, 0, -1}) == MoveStyle::Entry);  // a plunge
  CHECK(styleOf(QStringLiteral("line"), {0, 0, 0}, {10, 0, -1}) == MoveStyle::Ramp); // a ramp (mitcad#3017)
  CHECK(styleOf(QStringLiteral("arc"), {5, 0, 0}, {5, 0, -1}) == MoveStyle::Ramp);   // a whole turn of a helix
  CHECK(styleOf(QStringLiteral("line"), {0, 0, -1}, {10, 0, -1}) == MoveStyle::Feed);
  CHECK(styleOf(QStringLiteral("line"), {0, 0, -1}, {0, 0, 2}) == MoveStyle::Feed); // up at the feed
}

void arcTests() {
  // A quarter counter-clockwise from (5, 0) to (0, 5) about the origin:
  // 18 steps of 5 degrees, every point on the circle, ending at the end.
  const std::vector<Point3> quarter = mitcad::cam::arcPoints({5, 0, 0}, {0, 5, 0}, {0, 0}, true);
  CHECK(quarter.size() == 18);
  CHECK(same(quarter.back(), {0, 5, 0}));
  for (const Point3& p : quarter) {
    CHECK(same(std::hypot(p[0], p[1]), 5.0));
    CHECK(p[0] >= -1e-9 && p[1] >= -1e-9);
  }
  // Clockwise the other way round: three quarters, through negative Y.
  const std::vector<Point3> threeQuarters = mitcad::cam::arcPoints({5, 0, 0}, {0, 5, 0}, {0, 0}, false);
  CHECK(threeQuarters.size() == 54);
  CHECK(threeQuarters.at(17)[1] < 0.0);
  // A full turn down a helix: 72 steps, Z going down evenly.
  const std::vector<Point3> helix = mitcad::cam::arcPoints({5, 0, 0}, {5, 0, -2}, {0, 0}, true);
  CHECK(helix.size() == 72);
  CHECK(same(helix.at(35)[2], -1.0));
  CHECK(same(helix.back(), {5, 0, -2}));
}

void linesTests() {
  // From above the start: a rapid down, a plunge, a cut along X, a
  // quarter arc, a rapid up.
  const QJsonArray moves{rapid(0, 0, 5), rapid(0, 0, 1), line(0, 0, -2), line(10, 0, -2),
                         arc(15, 5, -2, 10, 5, true), rapid(15, 5, 5)};
  std::optional<Point3> at;
  const mitcad::cam::PathLines lines = mitcad::cam::pathLines(moves, turned(), at);
  CHECK(lines.moves == 6);
  CHECK(lines.rapidMoves == 3); // the first one only places the start
  CHECK(lines.entryMoves == 1);
  CHECK(lines.feedMoves == 2);
  CHECK(lines.rapids.size() == 12);
  CHECK(lines.entries.size() == 6);
  CHECK(lines.feeds.size() == 6 + 18 * 6);
  CHECK(at && same(*at, {15, 5, 5}));
  // The plunge in the design: from (0, 0, 1) to (0, 0, -2) of the work.
  CHECK(same(lines.entries.at(2), 31.0) && same(lines.entries.at(5), 28.0));
  // The cut along the work's X runs along the design's Y.
  CHECK(same(lines.feeds.at(3), 10.0) && same(lines.feeds.at(4), 30.0));
  CHECK(mitcad::cam::pathLinesLog(QStringLiteral("Contour 1"), lines) ==
        QStringLiteral("Contour 1: 6 moves (rapid 3, feed 2, entry 1), 22 segments"));

  // The next operation goes on from where the last one left the tool.
  std::optional<Point3> next = at;
  const mitcad::cam::PathLines more = mitcad::cam::pathLines(QJsonArray{rapid(0, 0, 5)}, turned(), next);
  CHECK(more.rapidMoves == 1 && more.rapids.size() == 6);
}

void rampLinesTests() {
  // A ramp down the contour (mitcad#3017): a plunge to the top, a line and
  // a helix going down along the way, a level line at the bottom.
  const QJsonArray moves{rapid(0, 0, 5), line(0, 0, 0), line(10, 0, -1), arc(10, 10, -2, 10, 5, true),
                         line(0, 10, -2)};
  // A milling setup's: the two going down along the way apart from the plunge.
  std::optional<Point3> at;
  const mitcad::cam::PathLines milled = mitcad::cam::pathLines(moves, turned(), at, true);
  CHECK(milled.entryMoves == 1 && milled.rampMoves == 2 && milled.feedMoves == 1);
  CHECK(milled.entries.size() == 6);
  CHECK(milled.ramps.size() == 6 + 36 * 6);
  CHECK(milled.segments() == 1 + 1 + 36 + 1);
  // The log counts them with the entries, as before.
  CHECK(mitcad::cam::pathLinesLog(QStringLiteral("Contour 2"), milled) ==
        QStringLiteral("Contour 2: 5 moves (rapid 1, feed 1, entry 3), 39 segments"));
  // A lathe's (and a points profile's): all entries, as before.
  std::optional<Point3> again;
  const mitcad::cam::PathLines turnedLines = mitcad::cam::pathLines(moves, turned(), again);
  CHECK(turnedLines.entryMoves == 3 && turnedLines.rampMoves == 0 && turnedLines.ramps.empty());
  CHECK(turnedLines.entries.size() == milled.entries.size() + milled.ramps.size());
  CHECK(turnedLines.segments() == milled.segments());
}

void feedScaleTests() {
  using namespace mitcad::cam;
  const auto at = [](QJsonObject move, double feed) {
    move.insert(QStringLiteral("feed"), feed);
    return move;
  };
  // A slot cut slowed on its first half and on an arc (mitcad#8014).
  const QJsonArray moves{rapid(0, 0, 5),           at(line(0, 0, -2), 300), at(line(10, 0, -2), 400),
                         at(line(20, 0, -2), 1000), at(arc(25, 5, -2, 20, 5, true), 400)};
  std::optional<Point3> tool;
  const PathLines lines = pathLines(moves, turned(), tool, true);
  CHECK(lines.entryRates == std::vector<float>{300.0F});
  CHECK(lines.feedRates.size() * 6 == lines.feeds.size());
  CHECK(lines.feedRates.at(0) == 400.0F && lines.feedRates.at(1) == 1000.0F && lines.feedRates.back() == 400.0F);

  std::vector<double> rates;
  addRates(lines, rates);
  const FeedScale scale = FeedScale::of(rates);
  CHECK((scale.feeds == std::vector<double>{300.0, 400.0, 1000.0}));
  CHECK(same(scale.share(0), 0.0) && same(scale.share(1), 1.0 / 7.0) && same(scale.share(2), 1.0));
  // Each cut in the group of its feed, none lost.
  const std::vector<ToolpathScene::Group> groups = groupsByFeed({&lines}, scale);
  CHECK(groups.size() == 3);
  CHECK(groups.at(1).segments.size() == 19 * 6 && same(groups.at(1).share, scale.share(1)));
  CHECK(groups.at(2).segments.size() == 6 && same(groups.at(2).segments.at(1), 30.0));

  // One feed alone, none, and more than there are colors.
  CHECK(same(FeedScale::of({500.0, 500.0}).share(0), 1.0));
  CHECK(FeedScale::of({}).feeds.empty() && groupsByFeed({&lines}, {}).empty());
  std::vector<double> many;
  for (int k = 0; k <= 100; ++k) {
    many.push_back(100.0 + k);
  }
  const FeedScale wide = FeedScale::of(many);
  CHECK(wide.feeds.size() == FeedScale::kColors);
  CHECK(wide.stepOf(100.0) == 0 && wide.stepOf(200.0) == FeedScale::kColors - 1 && wide.stepOf(104.0) == 0);
}

// A setup as `cam_toolpaths` answers for it: its operations' moves by id,
// and what was asked of it.
struct FakeSetup {
  QHash<int, QJsonArray> moves;
  QJsonObject work{{QStringLiteral("origin"), xyz(10, 20, 30)}};
  bool turning = false;
  QList<QList<int>> asked;

  QJsonObject answer(const QJsonArray& ids) {
    QList<int> these;
    QJsonArray operations;
    for (const QJsonValue& id : ids) {
      these.append(id.toInt());
      operations.append(QJsonObject{{QStringLiteral("id"), id},
                                    {QStringLiteral("toolpath"),
                                     QJsonObject{{QStringLiteral("moves"), moves.value(id.toInt())}}}});
    }
    asked.append(these);
    QJsonObject out{{QStringLiteral("work"), work}, {QStringLiteral("operations"), operations}};
    if (turning) {
      out.insert(QStringLiteral("turning"), true);
    }
    return out;
  }
};

QList<int> keep(FakeSetup& setup, const QList<mitcad::cam::GeneratedOperation>& operations,
                mitcad::cam::KeptToolpaths& kept) {
  setup.asked.clear();
  return mitcad::cam::keepToolpaths(
      operations, mitcad::cam::WorkFrame::of(setup.work),
      [&setup](const QJsonArray& ids) { return setup.answer(ids); }, kept);
}

// The kept lines are those of a setup read whole.
bool asReadWhole(FakeSetup& setup, const QList<mitcad::cam::GeneratedOperation>& operations,
                 const mitcad::cam::KeptToolpaths& kept) {
  mitcad::cam::KeptToolpaths whole;
  keep(setup, operations, whole);
  for (const mitcad::cam::GeneratedOperation& op : operations) {
    const mitcad::cam::KeptToolpath* a = mitcad::cam::keptToolpath(kept, op.id, op.generated);
    const mitcad::cam::KeptToolpath* b = mitcad::cam::keptToolpath(whole, op.id, op.generated);
    if (a == nullptr || b == nullptr) {
      if (a != b) {
        return false;
      }
      continue;
    }
    if (a->start != b->start || a->end != b->end || a->lines.moves != b->lines.moves ||
        a->lines.rapidMoves != b->lines.rapidMoves || a->lines.rapids != b->lines.rapids ||
        a->lines.feeds != b->lines.feeds || a->lines.entries != b->lines.entries || a->lines.ramps != b->lines.ramps) {
      return false;
    }
  }
  return true;
}

void keptLinesTests() {
  using Operations = QList<mitcad::cam::GeneratedOperation>;
  const auto cut = [](double x, double y, double up) {
    return QJsonArray{rapid(x, y, 5), line(x, y, -1), line(x + 10, y, -2), rapid(x + 10, y, up)};
  };
  FakeSetup setup;
  setup.moves = {{1, cut(0, 0, 5)}, {2, cut(0, 10, 5)}, {3, cut(0, 20, 5)}};
  mitcad::cam::KeptToolpaths kept;
  Operations operations{{1, QStringLiteral("a")}, {2, QStringLiteral("b")}, {3, QStringLiteral("c")}};

  // The first Generate reads every operation, once.
  CHECK((keep(setup, operations, kept) == QList<int>{1, 2, 3}));
  CHECK((setup.asked == QList<QList<int>>{{1, 2, 3}}));
  CHECK(asReadWhole(setup, operations, kept));
  // Nothing changed: nothing is asked.
  CHECK(keep(setup, operations, kept).isEmpty());
  CHECK(setup.asked.isEmpty());

  // One changed, its end where it was: it alone.
  setup.moves[2] = QJsonArray{rapid(0, 10, 5), line(0, 10, -3), rapid(10, 10, 5)};
  operations[1].generated = QStringLiteral("b2");
  CHECK((keep(setup, operations, kept) == QList<int>{2}));
  CHECK((setup.asked == QList<QList<int>>{{2}}));
  CHECK(asReadWhole(setup, operations, kept));
  // Its end moved: it and the one after it.
  setup.moves[2] = cut(0, 10, 9);
  operations[1].generated = QStringLiteral("b3");
  CHECK((keep(setup, operations, kept) == QList<int>{2, 3}));
  CHECK((setup.asked == QList<QList<int>>{{2}, {3}}));
  CHECK(asReadWhole(setup, operations, kept));
  // The last one's end is nobody's start.
  setup.moves[3] = cut(0, 20, 9);
  operations[2].generated = QStringLiteral("c2");
  CHECK((keep(setup, operations, kept) == QList<int>{3}));
  CHECK(asReadWhole(setup, operations, kept));

  // Undone to a fingerprint still kept: only the one after it, whose lines
  // start where that one ends.
  setup.moves[2] = QJsonArray{rapid(0, 10, 5), line(0, 10, -3), rapid(10, 10, 5)};
  operations[1].generated = QStringLiteral("b2");
  CHECK((keep(setup, operations, kept) == QList<int>{3}));
  CHECK(kept.value(2).size() == 3 && kept.value(2).first().generated == QStringLiteral("b2"));
  CHECK(asReadWhole(setup, operations, kept));

  // Reordered: the last one first has no rapid to it, and the tool comes
  // from it to the one that was first; the third follows the same one as
  // before.
  operations = {operations.at(2), operations.at(0), operations.at(1)};
  CHECK((keep(setup, operations, kept) == QList<int>{3, 1}));
  CHECK(asReadWhole(setup, operations, kept));
  CHECK(!mitcad::cam::keptToolpath(kept, 3, QStringLiteral("c2"))->start);
  // One left out (suppressed): the one after it starts elsewhere.
  operations.removeAt(1);
  CHECK((keep(setup, operations, kept) == QList<int>{2}));
  CHECK(asReadWhole(setup, operations, kept));
  // An operation without moves leaves the tool where it is, and is no
  // toolpath to keep.
  setup.moves[4] = QJsonArray();
  operations.insert(1, mitcad::cam::GeneratedOperation{4, QStringLiteral("d")});
  CHECK(keep(setup, operations, kept).isEmpty());
  CHECK(mitcad::cam::keptToolpath(kept, 4, QStringLiteral("d")) == nullptr);
  CHECK(asReadWhole(setup, operations, kept));

  // The setup's work frame elsewhere in the design: every one is drawn
  // there.
  setup.work.insert(QStringLiteral("origin"), xyz(10, 20, 35));
  CHECK((keep(setup, operations, kept) == QList<int>{3, 2}));
  CHECK(asReadWhole(setup, operations, kept));

  // A lathe's ramps stay with its entries.
  FakeSetup lathe;
  lathe.turning = true;
  lathe.moves.insert(1, cut(0, 0, 5));
  mitcad::cam::KeptToolpaths turnedLines;
  keep(lathe, Operations{mitcad::cam::GeneratedOperation{1, QStringLiteral("a")}}, turnedLines);
  CHECK(turnedLines.value(1).first().lines.rampMoves == 0 && turnedLines.value(1).first().lines.entryMoves == 2);

  // The log's: where the lines start and end.
  CHECK(mitcad::cam::toolpathLinkLog(QStringLiteral("Contour 1"), turnedLines.value(1).first()) ==
        QStringLiteral("Contour 1 from none to 10, 0, 5, 3 segments"));

  // A read that fails keeps what there was.
  operations[0].generated = QStringLiteral("c3");
  const mitcad::cam::WorkFrame frame = mitcad::cam::WorkFrame::of(setup.work);
  bool thrown = false;
  try {
    mitcad::cam::keepToolpaths(
        operations, frame, [](const QJsonArray&) -> QJsonObject { throw std::runtime_error("refused"); }, kept);
  } catch (const std::runtime_error&) {
    thrown = true;
  }
  CHECK(thrown);
  CHECK(mitcad::cam::keptToolpath(kept, 3, QStringLiteral("c2")) != nullptr);
}

void simulateKindTests() {
  const auto setup = [](bool turning, const QJsonArray& operations) {
    QJsonObject out{{QStringLiteral("operations"), operations}};
    if (turning) {
      out.insert(QStringLiteral("turning"), true);
    }
    return out;
  };
  const auto operation = [](const char* type) {
    return QJsonObject{{QStringLiteral("kind"), QJsonObject{{QStringLiteral("type"), QLatin1String(type)}}}};
  };
  QJsonObject sub = operation("turn_face");
  sub.insert(QStringLiteral("sub_spindle"), true);
  QJsonObject suppressed = operation("contour");
  suppressed.insert(QStringLiteral("suppressed"), true);
  CHECK(!mitcad::cam::playsMillTurn(setup(false, {operation("contour")})));
  CHECK(!mitcad::cam::playsMillTurn(setup(true, {operation("turn_rough"), operation("turn_drill"), suppressed})));
  CHECK(mitcad::cam::playsMillTurn(setup(true, {operation("turn_rough"), operation("contour")})));
  CHECK(mitcad::cam::playsMillTurn(setup(true, {operation("turn_rough"), sub})));

  // The moves, or only their number.
  const auto path = [](const QJsonValue& moves) {
    return QJsonObject{{QStringLiteral("toolpath"), QJsonObject{{QStringLiteral("moves"), moves}}}};
  };
  CHECK(mitcad::cam::hasMoves(path(QJsonArray{rapid(0, 0, 5)})));
  CHECK(mitcad::cam::hasMoves(path(12)));
  CHECK(!mitcad::cam::hasMoves(path(QJsonArray())));
  CHECK(!mitcad::cam::hasMoves(path(0)));
  CHECK(!mitcad::cam::hasMoves({{QStringLiteral("error"), QStringLiteral("no tool")}}));
}

void playbackTests() {
  const QJsonArray moves{rapid(0, 0, 5), line(0, 0, -1), arc(10, 0, -1, 5, 0, true)};
  std::optional<Point3> at;
  std::vector<mitcad::cam::PlaybackPoint> points;
  mitcad::cam::appendPlayback(moves, turned(), 2, at, points);
  // The start, the plunge's end, the half turn's 36 steps.
  CHECK(points.size() == 1 + 1 + 36);
  CHECK(points.front().operation == 2 && points.front().move == 0);
  CHECK(points.back().move == 2);
  CHECK(same(points.back().at, turned().toModel({10, 0, -1})));
}

void sceneTests() {
  mitcad::cam::ToolpathScene scene;
  CHECK(scene.empty());
  CHECK(scene.log() == QStringLiteral("CAM toolpath overlay: none"));
  scene.groups.push_back({mitcad::cam::ToolpathScene::Look::Rapid, std::vector<float>(12, 0.0f)});
  scene.groups.push_back({mitcad::cam::ToolpathScene::Look::Feed, std::vector<float>(18, 0.0f)});
  scene.groups.push_back({mitcad::cam::ToolpathScene::Look::Entry, std::vector<float>(6, 0.0f)});
  CHECK(!scene.empty());
  CHECK(scene.log() ==
        QStringLiteral("CAM toolpath overlay: 3 groups, 6 segments (rapid 2, feed 3, entry 1, stale 0)"));
  scene.tool = mitcad::cam::ToolpathScene::Tool{{10, 20.5, -1}, {0, 0, 1}, 6.0, 18.0};
  CHECK(scene.log().endsWith(QStringLiteral("; tool at 10, 20.5, -1")));
  // Without marks the line ends with the tool, as before.
  CHECK(!scene.log().contains(QStringLiteral("marks")));

  // A cross alone (Frame Worst Leftover and Gouge, mitcad#6619): something
  // to draw, named in the log with its place.
  mitcad::cam::ToolpathScene cross;
  cross.marks = {8.0f,  20.5f, -1.0f, 12.0f, 20.5f, -1.0f, 10.0f, 18.5f, -1.0f,
                 10.0f, 22.5f, -1.0f, 10.0f, 20.5f, -3.0f, 10.0f, 20.5f, 1.0f};
  CHECK(!cross.empty());
  CHECK(cross.log() == QStringLiteral("CAM toolpath overlay: 0 groups, 0 segments (rapid 0, feed 0, entry 0, "
                                      "stale 0); marks 3 at 10, 20.5, -1"));
  // What the view draws apart from the lines has them, the tool and the
  // machine's parts, and no group.
  scene.marks = cross.marks;
  scene.machine = std::vector<float>(6, 1.0f);
  CHECK(scene.log().endsWith(QStringLiteral("; tool at 10, 20.5, -1; marks 3 at 10, 20.5, -1")));
  const mitcad::cam::ToolpathScene moving = scene.moving();
  CHECK(moving.groups.empty());
  CHECK(moving.marks == scene.marks && moving.machine == scene.machine);
  CHECK(moving.tool && same(moving.tool->tip, scene.tool->tip));
  CHECK(!cross.moving().empty());
  cross.marks.clear();
  CHECK(cross.empty());
  CHECK(cross.log() == QStringLiteral("CAM toolpath overlay: none"));
  CHECK(mitcad::cam::shortNumber(-0.0001) == QStringLiteral("0"));
  CHECK(mitcad::cam::shortNumber(12.5) == QStringLiteral("12.5"));
}

} // namespace

int camToolpathsTests() {
  failures = 0;
  frameTests();
  styleTests();
  arcTests();
  linesTests();
  rampLinesTests();
  feedScaleTests();
  keptLinesTests();
  simulateKindTests();
  playbackTests();
  sceneTests();
  return failures;
}
MITCAD_UNIT_TEST(camToolpathsTests);
