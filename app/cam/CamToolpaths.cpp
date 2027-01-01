// SPDX-License-Identifier: MIT
// Toolpaths as segments in the design and the tool's places along them
// (mitcad#1013; CamToolpaths.hpp).
#include "CamToolpaths.hpp"

#include <algorithm>
#include <cmath>

#include <QJsonValue>

namespace mitcad::cam {
namespace {

constexpr double kPi = 3.14159265358979323846;
// Arcs are drawn in steps of at most this angle.
constexpr double kArcStep = 5.0 * kPi / 180.0;

Point3 pointOf(const QJsonValue& value, const Point3& fallback) {
  const QJsonArray xyz = value.toArray();
  if (xyz.size() != 3) {
    return fallback;
  }
  return {xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble()};
}

double length(const Point3& v) { return std::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]); }

Point3 unit(const Point3& v, const Point3& fallback) {
  const double l = length(v);
  if (!(l > 1e-12)) {
    return fallback;
  }
  return {v[0] / l, v[1] / l, v[2] / l};
}

void addSegment(std::vector<float>& out, const Point3& a, const Point3& b) {
  for (const Point3* p : {&a, &b}) {
    for (int k = 0; k < 3; ++k) {
      out.push_back(static_cast<float>((*p)[static_cast<std::size_t>(k)]));
    }
  }
}

bool sameFrame(const WorkFrame& a, const WorkFrame& b) {
  return a.valid == b.valid && a.origin == b.origin && a.x == b.x && a.y == b.y && a.z == b.z;
}

QJsonArray movesOf(const QJsonObject& operation) {
  return operation.value(QStringLiteral("toolpath")).toObject().value(QStringLiteral("moves")).toArray();
}

QString placeText(const std::optional<Point3>& place) {
  if (!place) {
    return QStringLiteral("none");
  }
  return QStringLiteral("%1, %2, %3").arg(shortNumber((*place)[0]), shortNumber((*place)[1]), shortNumber((*place)[2]));
}

// The work points a move passes through after `from`: its end, and an
// arc's points on the way.
std::vector<Point3> movePoints(const QJsonObject& move, const Point3& from, const Point3& to) {
  if (move.value(QStringLiteral("kind")).toString() != QStringLiteral("arc")) {
    return {to};
  }
  const QJsonArray center = move.value(QStringLiteral("center")).toArray();
  if (center.size() != 2) {
    return {to};
  }
  return arcPoints(from, to, {center.at(0).toDouble(), center.at(1).toDouble()},
                   move.value(QStringLiteral("ccw")).toBool());
}

} // namespace

WorkFrame WorkFrame::of(const QJsonObject& work) {
  WorkFrame frame;
  if (work.isEmpty() || work.contains(QStringLiteral("error"))) {
    return frame;
  }
  frame.origin = pointOf(work.value(QStringLiteral("origin")), frame.origin);
  frame.x = unit(pointOf(work.value(QStringLiteral("x")), frame.x), {1.0, 0.0, 0.0});
  frame.y = unit(pointOf(work.value(QStringLiteral("y")), frame.y), {0.0, 1.0, 0.0});
  frame.z = unit(pointOf(work.value(QStringLiteral("z")), frame.z), {0.0, 0.0, 1.0});
  frame.valid = work.contains(QStringLiteral("origin"));
  return frame;
}

Point3 WorkFrame::toModel(const Point3& p) const {
  const Point3 d = directionToModel(p);
  return {origin[0] + d[0], origin[1] + d[1], origin[2] + d[2]};
}

Point3 WorkFrame::toWork(const Point3& p) const {
  return directionToWork({p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]});
}

Point3 WorkFrame::directionToWork(const Point3& d) const {
  const auto dot = [&d](const Point3& a) { return a[0] * d[0] + a[1] * d[1] + a[2] * d[2]; };
  return {dot(x), dot(y), dot(z)};
}

Point3 WorkFrame::directionToModel(const Point3& d) const {
  Point3 out{};
  for (std::size_t k = 0; k < 3; ++k) {
    out[k] = x[k] * d[0] + y[k] * d[1] + z[k] * d[2];
  }
  return out;
}

MoveStyle styleOf(const QString& kind, const Point3& from, const Point3& to) {
  if (kind == QStringLiteral("rapid")) {
    return MoveStyle::Rapid;
  }
  if (!(to[2] < from[2] - 1e-6)) {
    return MoveStyle::Feed;
  }
  const bool along = kind == QStringLiteral("arc") || std::hypot(to[0] - from[0], to[1] - from[1]) > 1e-6;
  return along ? MoveStyle::Ramp : MoveStyle::Entry;
}

std::vector<Point3> arcPoints(const Point3& from, const Point3& to, const std::array<double, 2>& center, bool ccw) {
  const double fx = from[0] - center[0];
  const double fy = from[1] - center[1];
  const double tx = to[0] - center[0];
  const double ty = to[1] - center[1];
  const double radius = std::hypot(fx, fy);
  if (!(radius > 1e-9)) {
    return {to};
  }
  const double start = std::atan2(fy, fx);
  const double end = std::atan2(ty, tx);
  const bool fullTurn = std::hypot(to[0] - from[0], to[1] - from[1]) < 1e-9;
  double sweep = end - start;
  if (ccw) {
    while (sweep <= 0.0) {
      sweep += 2.0 * kPi;
    }
    if (fullTurn) {
      sweep = 2.0 * kPi;
    }
  } else {
    while (sweep >= 0.0) {
      sweep -= 2.0 * kPi;
    }
    if (fullTurn) {
      sweep = -2.0 * kPi;
    }
  }
  // Whole steps of 5 degrees stay whole (a quarter is 18, not 19).
  const int steps = std::clamp(static_cast<int>(std::ceil(std::abs(sweep) / kArcStep - 1e-9)), 1, 720);
  std::vector<Point3> points;
  points.reserve(static_cast<std::size_t>(steps));
  for (int i = 1; i < steps; ++i) {
    const double t = static_cast<double>(i) / steps;
    const double angle = start + sweep * t;
    points.push_back({center[0] + radius * std::cos(angle), center[1] + radius * std::sin(angle),
                      from[2] + (to[2] - from[2]) * t});
  }
  points.push_back(to);
  return points;
}

PathLines pathLines(const QJsonArray& moves, const WorkFrame& frame, std::optional<Point3>& at, bool ramps) {
  PathLines lines;
  for (const QJsonValue& value : moves) {
    const QJsonObject move = value.toObject();
    const QString kind = move.value(QStringLiteral("kind")).toString();
    const Point3 to = pointOf(move.value(QStringLiteral("to")), at.value_or(Point3{0.0, 0.0, 0.0}));
    ++lines.moves;
    if (!at) {
      at = to;
      ++lines.rapidMoves;
      continue;
    }
    const Point3 from = *at;
    MoveStyle style = styleOf(kind, from, to);
    if (style == MoveStyle::Ramp && !ramps) {
      style = MoveStyle::Entry;
    }
    std::vector<float>& out = style == MoveStyle::Rapid  ? lines.rapids
                              : style == MoveStyle::Entry ? lines.entries
                              : style == MoveStyle::Ramp  ? lines.ramps
                                                          : lines.feeds;
    switch (style) {
    case MoveStyle::Rapid:
      ++lines.rapidMoves;
      break;
    case MoveStyle::Entry:
      ++lines.entryMoves;
      break;
    case MoveStyle::Ramp:
      ++lines.rampMoves;
      break;
    case MoveStyle::Feed:
      ++lines.feedMoves;
      break;
    }
    std::vector<float>* const rates = style == MoveStyle::Rapid   ? nullptr
                                      : style == MoveStyle::Entry ? &lines.entryRates
                                      : style == MoveStyle::Ramp  ? &lines.rampRates
                                                                  : &lines.feedRates;
    const auto rate = static_cast<float>(move.value(QStringLiteral("feed")).toDouble());
    Point3 previous = frame.toModel(from);
    for (const Point3& point : movePoints(move, from, to)) {
      const Point3 here = frame.toModel(point);
      addSegment(out, previous, here);
      if (rates != nullptr) {
        rates->push_back(rate);
      }
      previous = here;
    }
    at = to;
  }
  return lines;
}

FeedScale FeedScale::of(std::vector<double> rates) {
  // Nearer than any readout tells apart: one feed.
  constexpr double kSame = 0.01;
  std::sort(rates.begin(), rates.end());
  FeedScale scale;
  for (const double rate : rates) {
    if (scale.feeds.empty() || rate - scale.feeds.back() > kSame) {
      scale.feeds.push_back(rate);
    }
  }
  if (scale.feeds.size() > kColors) {
    const double low = scale.feeds.front();
    const double high = scale.feeds.back();
    scale.feeds.clear();
    for (std::size_t k = 0; k < kColors; ++k) {
      scale.feeds.push_back(low + (high - low) * static_cast<double>(k) / static_cast<double>(kColors - 1));
    }
  }
  return scale;
}

std::size_t FeedScale::stepOf(double rate) const {
  const auto above = std::lower_bound(feeds.begin(), feeds.end(), rate);
  if (above == feeds.begin()) {
    return 0;
  }
  const auto step = static_cast<std::size_t>(above - feeds.begin());
  return above == feeds.end() || rate - feeds.at(step - 1) < *above - rate ? step - 1 : step;
}

double FeedScale::share(std::size_t step) const {
  // One feed alone is the fastest.
  const double range = feeds.empty() ? 0.0 : feeds.back() - feeds.front();
  return range > 0.0 ? (feeds.at(step) - feeds.front()) / range : 1.0;
}

void addRates(const PathLines& lines, std::vector<double>& rates) {
  for (const std::vector<float>* from : {&lines.feedRates, &lines.entryRates, &lines.rampRates}) {
    std::vector<float> each = *from;
    std::sort(each.begin(), each.end());
    each.erase(std::unique(each.begin(), each.end()), each.end());
    rates.insert(rates.end(), each.begin(), each.end());
  }
}

std::vector<ToolpathScene::Group> groupsByFeed(const std::vector<const PathLines*>& lines, const FeedScale& scale) {
  std::vector<ToolpathScene::Group> groups;
  if (scale.feeds.empty()) {
    return groups;
  }
  for (std::size_t step = 0; step < scale.feeds.size(); ++step) {
    groups.push_back({ToolpathScene::Look::ByFeed, {}, scale.share(step)});
  }
  const auto add = [&](const std::vector<float>& segments, const std::vector<float>& rates) {
    for (std::size_t s = 0; s < rates.size() && (s + 1) * 6 <= segments.size(); ++s) {
      std::vector<float>& to = groups.at(scale.stepOf(static_cast<double>(rates[s]))).segments;
      const auto from = segments.begin() + static_cast<std::ptrdiff_t>(s * 6);
      to.insert(to.end(), from, from + 6);
    }
  };
  for (const PathLines* path : lines) {
    add(path->feeds, path->feedRates);
    add(path->entries, path->entryRates);
    add(path->ramps, path->rampRates);
  }
  groups.erase(std::remove_if(groups.begin(), groups.end(),
                              [](const ToolpathScene::Group& group) { return group.segments.empty(); }),
               groups.end());
  return groups;
}

void appendPlayback(const QJsonArray& moves, const WorkFrame& frame, int operation, std::optional<Point3>& at,
                    std::vector<PlaybackPoint>& points) {
  appendPlayback(QJsonObject{{QStringLiteral("toolpath"), QJsonObject{{QStringLiteral("moves"), moves}}}}, frame,
                 operation, at, points);
}

int appendPlayback(const QJsonObject& operation, const WorkFrame& frame, int index, std::optional<Point3>& at,
                   std::vector<PlaybackPoint>& points) {
  const QJsonArray moves = operation.value(QStringLiteral("toolpath")).toObject().value(QStringLiteral("moves")).toArray();
  const QJsonArray source = operation.value(QStringLiteral("source_moves")).toArray();
  const QJsonArray workMoves =
      operation.value(QStringLiteral("work_toolpath")).toObject().value(QStringLiteral("moves")).toArray();
  const bool bySource = source.size() == moves.size();
  const bool programMoves = workMoves.size() == moves.size();
  int count = 0;
  for (qsizetype k = 0; k < moves.size(); ++k) {
    const QJsonObject move = moves.at(k).toObject();
    const Point3 to = pointOf(move.value(QStringLiteral("to")), at.value_or(Point3{0.0, 0.0, 0.0}));
    const std::vector<Point3> way = at ? movePoints(move, *at, to) : std::vector<Point3>{to};
    const int moveIndex = bySource ? source.at(k).toInt() : static_cast<int>(k);
    std::optional<double> feed;
    if (move.value(QStringLiteral("kind")).toString() != QStringLiteral("rapid")) {
      feed = move.value(QStringLiteral("feed")).toDouble();
    }
    // The program's place: the work move's end (a lathe's moves are
    // lines, one place each), else the drawn place.
    const std::optional<Point3> programEnd =
        programMoves ? std::optional<Point3>(pointOf(workMoves.at(k).toObject().value(QStringLiteral("to")), to))
                     : std::nullopt;
    for (std::size_t i = 0; i < way.size(); ++i) {
      const Point3& point = way.at(i);
      PlaybackPoint place;
      place.at = frame.toModel(point);
      place.operation = index;
      place.move = moveIndex;
      place.work = point;
      place.program = programEnd && i + 1 == way.size() ? *programEnd : point;
      place.feed = feed;
      points.push_back(place);
    }
    at = to;
    count = std::max(count, moveIndex + 1);
  }
  return count;
}

std::vector<int> moveEnds(const std::vector<PlaybackPoint>& points) {
  std::vector<int> ends;
  for (std::size_t i = 0; i < points.size(); ++i) {
    const bool last = i + 1 == points.size();
    if (last || points.at(i + 1).operation != points.at(i).operation || points.at(i + 1).move != points.at(i).move) {
      ends.push_back(static_cast<int>(i));
    }
  }
  return ends;
}

int nextMoveEnd(const std::vector<int>& ends, int index, int last) {
  const auto next = std::upper_bound(ends.begin(), ends.end(), index);
  if (next == ends.end()) {
    return std::max(0, last);
  }
  return std::min(*next, std::max(0, last));
}

int playbackAdvance(int points, double rate, double& carry) {
  // The normal pace: about 660 steps from start to end, a place a step at
  // the least.
  constexpr int kPlaySteps = 660;
  const int stride = std::max(1, points / kPlaySteps);
  carry += stride * std::max(0.0, rate);
  const double whole = std::floor(carry + 1e-9);
  carry = std::max(0.0, carry - whole);
  return static_cast<int>(whole);
}

const std::vector<double>& playbackRates() {
  static const std::vector<double> rates{0.1, 0.5, 1.0, 2.0, 5.0, 10.0};
  return rates;
}

std::vector<float> spindleNoseLines(const Point3& tip, const Point3& axis, double toolLength, double diameter,
                                    double length) {
  if (!(diameter > 0.0) || !(length > 0.0)) {
    return {};
  }
  const Point3 w = unit(axis, {0.0, 0.0, 1.0});
  // Two directions square to the axis.
  const Point3 helper = std::abs(w[2]) < 0.9 ? Point3{0.0, 0.0, 1.0} : Point3{1.0, 0.0, 0.0};
  const Point3 u = unit({helper[1] * w[2] - helper[2] * w[1], helper[2] * w[0] - helper[0] * w[2],
                         helper[0] * w[1] - helper[1] * w[0]},
                        {1.0, 0.0, 0.0});
  const Point3 v{w[1] * u[2] - w[2] * u[1], w[2] * u[0] - w[0] * u[2], w[0] * u[1] - w[1] * u[0]};
  const double radius = 0.5 * diameter;
  const auto at = [&](double up, double angle) {
    const double c = radius * std::cos(angle);
    const double s = radius * std::sin(angle);
    Point3 p{};
    for (std::size_t k = 0; k < 3; ++k) {
      p[k] = tip[k] + w[k] * up + u[k] * c + v[k] * s;
    }
    return p;
  };
  constexpr int kSteps = 24;
  const double bottom = std::max(0.0, toolLength);
  const double top = bottom + length;
  std::vector<float> out;
  for (const double up : {bottom, top}) {
    for (int k = 0; k < kSteps; ++k) {
      addSegment(out, at(up, 2.0 * kPi * k / kSteps), at(up, 2.0 * kPi * (k + 1) / kSteps));
    }
  }
  for (int k = 0; k < 4; ++k) {
    addSegment(out, at(bottom, 0.5 * kPi * k), at(top, 0.5 * kPi * k));
  }
  return out;
}

std::optional<double> latheSpindleRpm(const QJsonObject& spindle, double radius) {
  const QString kind = spindle.value(QStringLiteral("kind")).toString();
  if (kind == QStringLiteral("rpm")) {
    return spindle.value(QStringLiteral("rpm")).toDouble();
  }
  if (kind != QStringLiteral("css")) {
    return std::nullopt;
  }
  // As the model's TurnSpindle::rpm_at: the surface speed (m/min) on the
  // diameter, the limit on the axis.
  const double limit = spindle.value(QStringLiteral("max_rpm")).toDouble();
  const double diameter = 2.0 * std::abs(radius);
  if (diameter < 1e-9) {
    return limit;
  }
  return std::min(spindle.value(QStringLiteral("surface_speed")).toDouble() * 1000.0 / (kPi * diameter), limit);
}

RunTime runTimeOf(const QJsonArray& operations) {
  RunTime time;
  for (const QJsonValue& value : operations) {
    const QJsonObject op = value.toObject();
    if (op.contains(QStringLiteral("error"))) {
      time.partial = true;
    } else if (op.contains(QStringLiteral("toolpath"))) {
      time.minutes += op.value(QStringLiteral("duration")).toDouble();
    }
  }
  return time;
}

bool ToolpathScene::empty() const {
  return !tool && machine.empty() && marks.empty() &&
         std::all_of(groups.begin(), groups.end(), [](const Group& group) { return group.segments.empty(); });
}

ToolpathScene ToolpathScene::moving() const {
  ToolpathScene part;
  part.tool = tool;
  part.machine = machine;
  part.marks = marks;
  return part;
}

QString ToolpathScene::log() const {
  if (empty()) {
    return QStringLiteral("CAM toolpath overlay: none");
  }
  int total = 0;
  int rapid = 0;
  int feed = 0;
  int entry = 0;
  int stale = 0;
  int profile = 0;
  int byFeed = 0;
  int shown = 0;
  for (const Group& group : groups) {
    const int count = static_cast<int>(group.segments.size() / 6);
    if (count == 0) {
      continue;
    }
    ++shown;
    total += count;
    switch (group.look) {
    case Look::Rapid:
    case Look::CurrentRapid:
      rapid += count;
      break;
    case Look::Feed:
    case Look::Current:
      feed += count;
      break;
    case Look::Entry:
    case Look::Ramp: // counted with the entries: the log lines read as before
    case Look::CurrentEntry:
    case Look::CurrentRamp:
      entry += count;
      break;
    case Look::Stale:
      stale += count;
      break;
    case Look::Profile:
      profile += count;
      break;
    case Look::ByFeed:
      feed += count;
      ++byFeed;
      break;
    }
  }
  QString line = QStringLiteral("CAM toolpath overlay: %1 groups, %2 segments (rapid %3, feed %4, entry %5, stale %6)")
                     .arg(shown)
                     .arg(total)
                     .arg(rapid)
                     .arg(feed)
                     .arg(entry)
                     .arg(stale);
  if (profile > 0) {
    line += QStringLiteral("; profile %1").arg(profile);
  }
  if (byFeed > 0) {
    line += QStringLiteral("; by feed in %1 colors").arg(byFeed);
  }
  if (tool) {
    line += QStringLiteral("; tool at %1, %2, %3")
                .arg(shortNumber(tool->tip[0]), shortNumber(tool->tip[1]), shortNumber(tool->tip[2]));
  }
  if (marks.size() >= 6) {
    // The middle of the marks' box: a cross's place.
    Point3 middle{0.0, 0.0, 0.0};
    for (std::size_t k = 0; k < 3; ++k) {
      double low = marks[k];
      double high = marks[k];
      for (std::size_t i = k; i < marks.size(); i += 3) {
        low = std::min(low, static_cast<double>(marks[i]));
        high = std::max(high, static_cast<double>(marks[i]));
      }
      middle[k] = (low + high) / 2.0;
    }
    line += QStringLiteral("; marks %1 at %2, %3, %4")
                .arg(QString::number(static_cast<int>(marks.size() / 6)), shortNumber(middle[0]),
                     shortNumber(middle[1]), shortNumber(middle[2]));
  }
  return line;
}

const KeptToolpath* keptToolpath(const KeptToolpaths& kept, int operation, const QString& generated) {
  const auto found = kept.constFind(operation);
  if (found == kept.constEnd()) {
    return nullptr;
  }
  const auto one = std::find_if(found->cbegin(), found->cend(),
                                [&generated](const KeptToolpath& k) { return k.generated == generated; });
  return one != found->cend() ? &*one : nullptr;
}

QList<int> keepToolpaths(const QList<GeneratedOperation>& operations, const WorkFrame& frame,
                         const std::function<QJsonObject(const QJsonArray& ids)>& read, KeptToolpaths& kept) {
  // The moves read, by operation; the frame and the look they are drawn in.
  QHash<int, QJsonArray> moves;
  WorkFrame drawn = frame;
  bool ramps = true;
  const auto ask = [&](const QJsonArray& ids) {
    if (ids.isEmpty()) {
      return;
    }
    const QJsonObject answer = read(ids);
    const QJsonObject work = answer.value(QStringLiteral("work")).toObject();
    drawn = WorkFrame::of(work);
    // A milling setup's ramps apart from its plunges (mitcad#3017); a
    // lathe's toolpaths keep their look (going down there is along the
    // axis).
    ramps = !answer.value(QStringLiteral("turning")).toBool() && !work.contains(QStringLiteral("turning"));
    for (const QJsonValue& value : answer.value(QStringLiteral("operations")).toArray()) {
      const QJsonObject op = value.toObject();
      moves.insert(op.value(QStringLiteral("id")).toInt(), movesOf(op));
    }
  };
  const auto fits = [&](const GeneratedOperation& op) -> const KeptToolpath* {
    const KeptToolpath* one = keptToolpath(kept, op.id, op.generated);
    return one != nullptr && sameFrame(one->frame, frame) ? one : nullptr;
  };

  QJsonArray missing;
  for (const GeneratedOperation& op : operations) {
    if (fits(op) == nullptr) {
      missing.append(op.id);
    }
  }
  ask(missing);
  // Where the tool is before each operation, now that every end is known:
  // the kept lines that start elsewhere are read again. An operation
  // without moves leaves the tool where it is.
  QJsonArray relinked;
  std::optional<Point3> at;
  for (const GeneratedOperation& op : operations) {
    const auto found = moves.constFind(op.id);
    if (found != moves.constEnd()) {
      if (!found->isEmpty()) {
        at = pointOf(found->last().toObject().value(QStringLiteral("to")), at.value_or(Point3{0.0, 0.0, 0.0}));
      }
    } else if (const KeptToolpath* one = fits(op)) {
      if (one->start != at) {
        relinked.append(op.id);
      }
      at = one->end;
    }
  }
  ask(relinked);

  QList<int> asked;
  at.reset();
  for (const GeneratedOperation& op : operations) {
    const auto sameToolpath = [&op](const KeptToolpath& k) { return k.generated == op.generated; };
    const auto found = moves.constFind(op.id);
    if (found == moves.constEnd()) {
      if (fits(op) != nullptr) {
        // The one in use first.
        QList<KeptToolpath>& mine = kept[op.id];
        mine.move(std::find_if(mine.cbegin(), mine.cend(), sameToolpath) - mine.cbegin(), 0);
        at = mine.first().end;
      }
      continue;
    }
    if (found->isEmpty() || !drawn.valid || op.generated.isEmpty()) {
      continue;
    }
    KeptToolpath entry;
    entry.generated = op.generated;
    entry.frame = drawn;
    entry.start = at;
    entry.lines = pathLines(*found, drawn, at, ramps);
    entry.end = at;
    asked.append(op.id);
    QList<KeptToolpath>& mine = kept[op.id];
    mine.erase(std::remove_if(mine.begin(), mine.end(), sameToolpath), mine.end());
    mine.prepend(std::move(entry));
    while (mine.size() > 3) {
      mine.removeLast();
    }
  }
  return asked;
}

bool playsMillTurn(const QJsonObject& setup) {
  if (!setup.value(QStringLiteral("turning")).toBool()) {
    return false;
  }
  const QJsonArray operations = setup.value(QStringLiteral("operations")).toArray();
  return std::any_of(operations.begin(), operations.end(), [](const QJsonValue& value) {
    const QJsonObject op = value.toObject();
    const QString type = op.value(QStringLiteral("kind")).toObject().value(QStringLiteral("type")).toString();
    return !op.value(QStringLiteral("suppressed")).toBool() &&
           (op.value(QStringLiteral("sub_spindle")).toBool() || !type.startsWith(QStringLiteral("turn_")));
  });
}

bool hasMoves(const QJsonObject& operation) {
  const QJsonValue moves =
      operation.value(QStringLiteral("toolpath")).toObject().value(QStringLiteral("moves"));
  return moves.isArray() ? !moves.toArray().isEmpty() : moves.toInteger() > 0;
}

QString toolpathLinkLog(const QString& name, const KeptToolpath& kept) {
  return QStringLiteral("%1 from %2 to %3, %4 segments")
      .arg(name, placeText(kept.start), placeText(kept.end))
      .arg(kept.lines.segments());
}

QString pathLinesLog(const QString& name, const PathLines& lines) {
  return QStringLiteral("%1: %2 moves (rapid %3, feed %4, entry %5), %6 segments")
      .arg(name)
      .arg(lines.moves)
      .arg(lines.rapidMoves)
      .arg(lines.feedMoves)
      .arg(lines.entryMoves + lines.rampMoves) // the ramps with the entries, as before mitcad#3017
      .arg(lines.segments());
}

QString shortNumber(double value) {
  QString text = QString::number(value, 'f', 3);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

bool mainAfterSub(const QJsonObject& setup, int edited, bool sub) {
  if (sub) {
    return false;
  }
  const QJsonArray operations = setup.value(QStringLiteral("operations")).toArray();
  // Where the operation is: its own place, else last.
  qsizetype end = operations.size();
  for (qsizetype i = 0; i < operations.size(); ++i) {
    if (edited > 0 && operations.at(i).toObject().value(QStringLiteral("id")).toInt() == edited) {
      end = i;
      break;
    }
  }
  for (qsizetype i = 0; i < end; ++i) {
    const QJsonObject op = operations.at(i).toObject();
    if (op.value(QStringLiteral("sub_spindle")).toBool() && !op.value(QStringLiteral("suppressed")).toBool()) {
      return true;
    }
  }
  return false;
}

std::vector<float> subSpindleLines(const QJsonObject& subSpindle, double face, const WorkFrame& frame) {
  constexpr int kSteps = 24;
  std::vector<float> out;
  const auto at = [&frame, face](const QJsonArray& point, double angle) {
    const double behind = point.at(0).toDouble();
    const double radius = point.at(1).toDouble();
    return frame.toModel({radius * std::cos(angle), radius * std::sin(angle), face + behind});
  };
  for (const QJsonValue& value : subSpindle.value(QStringLiteral("outline")).toArray()) {
    const QJsonArray part = value.toArray();
    for (qsizetype i = 0; i < part.size(); ++i) {
      const QJsonArray point = part.at(i).toArray();
      if (point.size() != 2) {
        continue;
      }
      // A circle where the radius is above zero.
      if (point.at(1).toDouble() > 1e-9) {
        for (int k = 0; k < kSteps; ++k) {
          addSegment(out, at(point, 2.0 * kPi * k / kSteps), at(point, 2.0 * kPi * (k + 1) / kSteps));
        }
      }
      // Four lines to the next point.
      if (i + 1 < part.size()) {
        const QJsonArray next = part.at(i + 1).toArray();
        if (next.size() == 2) {
          for (int k = 0; k < 4; ++k) {
            const double angle = 0.5 * kPi * k;
            addSegment(out, at(point, angle), at(next, angle));
          }
        }
      }
    }
  }
  return out;
}

std::optional<double> subSpindleFace(const QJsonObject& subSpindle, int operation) {
  for (const QJsonValue& value : subSpindle.value(QStringLiteral("operations")).toArray()) {
    const QJsonObject entry = value.toObject();
    if (entry.value(QStringLiteral("id")).toInt() == operation) {
      const QJsonValue face = entry.value(QStringLiteral("face"));
      if (face.isDouble()) {
        return face.toDouble();
      }
      return std::nullopt;
    }
  }
  return std::nullopt;
}

QJsonObject operationEntry(const QJsonArray& list, int operation) {
  for (const QJsonValue& value : list) {
    const QJsonObject entry = value.toObject();
    if (entry.value(QStringLiteral("id")).toInt() == operation) {
      return entry;
    }
  }
  return {};
}

std::vector<float> zoneLines(const QJsonArray& zones, const WorkFrame& frame) {
  std::vector<float> out;
  for (const QJsonValue& value : zones) {
    const QJsonObject zone = value.toObject();
    const QJsonArray lo = zone.value(QStringLiteral("min")).toArray();
    const QJsonArray hi = zone.value(QStringLiteral("max")).toArray();
    if (lo.size() != 3 || hi.size() != 3) {
      continue;
    }
    const double x[2] = {lo.at(0).toDouble(), hi.at(0).toDouble()};
    const double y[2] = {lo.at(1).toDouble(), hi.at(1).toDouble()};
    const double z[2] = {lo.at(2).toDouble(), hi.at(2).toDouble()};
    const auto corner = [&frame, &x, &y, &z](int i, int j, int k) { return frame.toModel({x[i], y[j], z[k]}); };
    // Without depth in Y one rectangle, else the two faces at either Y
    // and the four edges between them.
    const int faces = y[1] - y[0] > 1e-9 ? 2 : 1;
    for (int j = 0; j < faces; ++j) {
      addSegment(out, corner(0, j, 0), corner(1, j, 0));
      addSegment(out, corner(1, j, 0), corner(1, j, 1));
      addSegment(out, corner(1, j, 1), corner(0, j, 1));
      addSegment(out, corner(0, j, 1), corner(0, j, 0));
    }
    if (faces == 2) {
      for (int i = 0; i < 2; ++i) {
        for (int k = 0; k < 2; ++k) {
          addSegment(out, corner(i, 0, k), corner(i, 1, k));
        }
      }
    }
  }
  return out;
}

std::vector<float> turretLines(const QJsonObject& turret, const Point3& tip, const WorkFrame& frame) {
  const QJsonArray xs = turret.value(QStringLiteral("x")).toArray();
  const QJsonArray zs = turret.value(QStringLiteral("z")).toArray();
  if (xs.size() != 2 || zs.size() != 2) {
    return {};
  }
  // The machine's X in the work X and Y: given, else away from the axis
  // through the tool (along X on the axis).
  double ux = 1.0;
  double uy = 0.0;
  const QJsonArray axis = turret.value(QStringLiteral("x_axis")).toArray();
  if (axis.size() == 2) {
    ux = axis.at(0).toDouble();
    uy = axis.at(1).toDouble();
  } else if (const double r = std::hypot(tip[0], tip[1]); r > 1e-9) {
    ux = tip[0] / r;
    uy = tip[1] / r;
  }
  const auto corner = [&](int i, int k) {
    const double along = xs.at(i).toDouble();
    return frame.toModel({tip[0] + ux * along, tip[1] + uy * along, tip[2] + zs.at(k).toDouble()});
  };
  std::vector<float> out;
  addSegment(out, corner(0, 0), corner(1, 0));
  addSegment(out, corner(1, 0), corner(1, 1));
  addSegment(out, corner(1, 1), corner(0, 1));
  addSegment(out, corner(0, 1), corner(0, 0));
  return out;
}

} // namespace mitcad::cam
