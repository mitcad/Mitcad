// SPDX-License-Identifier: MIT
#include "Sketch3dCut.hpp"

#include <algorithm>
#include <cmath>

#include <QJsonArray>
#include <QLineF>

#include "Sketch3dDraw.hpp"

namespace mitcad::sketch {
namespace {

constexpr double kJoined = 1e-5; // mm: two ends at one place
constexpr double kSame = 1e-6;   // mm: the same end of two previews

QJsonArray placeJson(const Xyz& at) { return {at[0], at[1], at[2]}; }

std::optional<Xyz> placeOf(const QJsonValue& value) {
  const QJsonArray a = value.toArray();
  if (a.size() != 3) {
    return std::nullopt;
  }
  return Xyz{a.at(0).toDouble(), a.at(1).toDouble(), a.at(2).toDouble()};
}

QJsonObject command(const char* name, const QString& sketch, bool preview) {
  QJsonObject cmd{{QStringLiteral("cmd"), QString::fromLatin1(name)}, {QStringLiteral("sketch"), sketch}};
  if (preview) {
    cmd.insert(QStringLiteral("preview"), true);
  }
  return cmd;
}

bool closedPath(const Path3& path) { return path.size() > 2 && distance(path.front(), path.back()) <= kJoined; }

} // namespace

QJsonObject trimCommand(const QString& sketch, const std::vector<CurvePick3>& picks, bool preview) {
  QJsonObject cmd = command("sketch3d.trim", sketch, preview);
  if (picks.size() == 1) {
    cmd.insert(QStringLiteral("curve"), picks.front().curve);
    cmd.insert(QStringLiteral("at"), placeJson(picks.front().at));
    return cmd;
  }
  QJsonArray pieces;
  for (const CurvePick3& pick : picks) {
    pieces.append(QJsonObject{{QStringLiteral("curve"), pick.curve}, {QStringLiteral("at"), placeJson(pick.at)}});
  }
  cmd.insert(QStringLiteral("pieces"), pieces);
  return cmd;
}

QJsonObject extendCommand(const QString& sketch, const CurvePick3& pick, const QJsonObject& target, bool preview) {
  QJsonObject cmd = command("sketch3d.extend", sketch, preview);
  cmd.insert(QStringLiteral("curve"), pick.curve);
  cmd.insert(QStringLiteral("at"), placeJson(pick.at));
  if (!target.isEmpty()) {
    cmd.insert(QStringLiteral("to"), target);
  }
  return cmd;
}

QJsonObject breakCommand(const QString& sketch, const CurvePick3& pick, bool atPoint, bool preview) {
  QJsonObject cmd = command("sketch3d.break", sketch, preview);
  cmd.insert(QStringLiteral("curve"), pick.curve);
  cmd.insert(QStringLiteral("at"), placeJson(pick.at));
  cmd.insert(QStringLiteral("mode"), atPoint ? QStringLiteral("point") : QStringLiteral("crossings"));
  return cmd;
}

QJsonObject breakAtPointCommand(const QString& sketch, const QString& curve, const QString& point) {
  QJsonObject cmd = command("sketch3d.break", sketch, false);
  cmd.insert(QStringLiteral("curve"), curve);
  cmd.insert(QStringLiteral("at"), point);
  cmd.insert(QStringLiteral("mode"), QStringLiteral("point"));
  return cmd;
}

QJsonObject offsetCommand(const QString& sketch, const QStringList& curves, const QJsonValue& by,
                          const std::optional<Xyz>& toward, bool roundCorners,
                          bool preview) {
  QJsonObject cmd = command("sketch3d.offset", sketch, preview);
  cmd.insert(QStringLiteral("curves"), QJsonArray::fromStringList(curves));
  cmd.insert(QStringLiteral("distance"), by);
  if (toward) {
    cmd.insert(QStringLiteral("toward"), placeJson(*toward));
  }
  cmd.insert(QStringLiteral("corners"), roundCorners ? QStringLiteral("round") : QStringLiteral("sharp"));
  return cmd;
}

std::vector<Path3> previewPaths(const QJsonObject& answer) {
  std::vector<Path3> paths;
  for (const QJsonValue& path : answer.value(QStringLiteral("paths")).toArray()) {
    Path3 points;
    for (const QJsonValue& point : path.toArray()) {
      if (const auto at = placeOf(point)) {
        points.push_back(*at);
      }
    }
    paths.push_back(std::move(points));
  }
  return paths;
}

std::vector<Xyz> previewPlaces(const QJsonObject& answer) {
  std::vector<Xyz> places;
  for (const QJsonValue& place : answer.value(QStringLiteral("places")).toArray()) {
    if (const auto at = placeOf(place)) {
      places.push_back(*at);
    }
  }
  return places;
}

std::optional<Xyz> previewNormal(const QJsonObject& answer) {
  const auto normal = placeOf(answer.value(QStringLiteral("normal")));
  return normal ? unit(*normal) : std::nullopt;
}

bool samePiece(const Path3& a, const Path3& b) {
  if (a.size() != b.size() || a.empty()) {
    return false;
  }
  // Two pieces of one curve share at most their ends: the point halfway
  // along tells a closed curve's two halves apart.
  const std::size_t middle = a.size() / 2;
  return distance(a.front(), b.front()) <= kSame && distance(a.back(), b.back()) <= kSame &&
         distance(a[middle], b[middle]) <= kSame;
}

ScreenPlace nearestOnScreen(const Path3& path, const QPointF& pointer, const Project3& project) {
  ScreenPlace best;
  if (path.empty()) {
    return best;
  }
  QPointF previous = project(path.front());
  best.at = path.front();
  best.pixels = QLineF(previous, pointer).length();
  for (std::size_t i = 1; i < path.size(); ++i) {
    const QPointF next = project(path[i]);
    const QPointF along = next - previous;
    const double squared = QPointF::dotProduct(along, along);
    const double f =
        squared > 1e-12 ? std::clamp(QPointF::dotProduct(pointer - previous, along) / squared, 0.0, 1.0) : 0.0;
    const double pixels = QLineF(previous + along * f, pointer).length();
    if (pixels < best.pixels) {
      best.pixels = pixels;
      best.at = add(path[i - 1], scaled(sub(path[i], path[i - 1]), f));
    }
    previous = next;
  }
  return best;
}

std::vector<std::pair<double, Xyz>> screenCrossings(const Path3& path, const QPointF& from, const QPointF& to,
                                                    const Project3& project) {
  std::vector<std::pair<double, Xyz>> found;
  const QPointF way = to - from;
  const auto across = [](const QPointF& a, const QPointF& b) { return a.x() * b.y() - a.y() * b.x(); };
  for (std::size_t i = 1; i < path.size(); ++i) {
    const QPointF start = project(path[i - 1]);
    const QPointF along = project(path[i]) - start;
    const double turn = across(way, along);
    if (std::abs(turn) < 1e-12) {
      continue; // beside each other
    }
    const double t = across(start - from, along) / turn;
    const double f = across(start - from, way) / turn;
    if (t < 0.0 || t > 1.0 || f < 0.0 || f > 1.0) {
      continue;
    }
    found.emplace_back(t, add(path[i - 1], scaled(sub(path[i], path[i - 1]), f)));
  }
  return found;
}

QStringList joinedChain(const std::vector<CurvePath3>& curves, const QString& picked) {
  const auto start =
      std::find_if(curves.begin(), curves.end(), [&picked](const CurvePath3& c) { return c.curve == picked; });
  if (start == curves.end() || start->points.size() < 2 || closedPath(start->points)) {
    return {picked};
  }
  QStringList chain{picked};
  for (const Xyz& end : {start->points.front(), start->points.back()}) {
    Xyz at = end;
    QString last = picked;
    for (;;) {
      // Curves that end here, the last one left out; more than one is a
      // branch, where the chain stops.
      const CurvePath3* next = nullptr;
      int ends = 0;
      for (const CurvePath3& c : curves) {
        if (c.curve == last || c.construction != start->construction || c.points.size() < 2 || closedPath(c.points)) {
          continue;
        }
        if (distance(c.points.front(), at) <= kJoined || distance(c.points.back(), at) <= kJoined) {
          next = &c;
          ++ends;
        }
      }
      if (ends != 1 || chain.contains(next->curve)) {
        break; // the end, a branch, or round to where the chain began
      }
      chain << next->curve;
      last = next->curve;
      at = distance(next->points.front(), at) <= kJoined ? next->points.back() : next->points.front();
    }
  }
  // As the sketch lists them.
  QStringList ordered;
  for (const CurvePath3& c : curves) {
    if (chain.contains(c.curve)) {
      ordered << c.curve;
    }
  }
  return ordered;
}

double distanceToPaths(const std::vector<Path3>& paths, const Xyz& at) {
  double best = 1e300;
  for (const Path3& path : paths) {
    for (std::size_t i = 0; i < path.size(); ++i) {
      if (i == 0) {
        best = std::min(best, distance(path[0], at));
        continue;
      }
      const Xyz along = sub(path[i], path[i - 1]);
      const double squared = dot(along, along);
      const double f = squared > 0.0 ? std::clamp(dot(sub(at, path[i - 1]), along) / squared, 0.0, 1.0) : 0.0;
      best = std::min(best, distance(add(path[i - 1], scaled(along, f)), at));
    }
  }
  return best;
}

} // namespace mitcad::sketch
