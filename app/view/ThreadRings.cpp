// SPDX-License-Identifier: MIT
#include "ThreadRings.hpp"

#include <algorithm>
#include <cmath>
#include <iterator>
#include <utility>

#include <QJsonValue>
#include <QSet>

#include <Precision.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

namespace mitcad {
namespace {

constexpr double kTurn = 6.283185307179586;
// A thread has at most so many rings, however long it is.
constexpr int kMostRings = 500;

gp_Pnt pointFrom(const QJsonValue& value) {
  const QJsonArray p = value.toArray();
  return gp_Pnt(p.at(0).toDouble(), p.at(1).toDouble(), p.at(2).toDouble());
}

// A ring's corners: as many as keep it round at its size.
int cornersOf(double radius) {
  return std::clamp(static_cast<int>(std::lround(14.0 * std::sqrt(std::max(radius, 0.0)))), 24, 96);
}

} // namespace

std::vector<ThreadRing> threadRings(const QJsonObject& thread, bool flat) {
  const double radius = thread.value(QStringLiteral("radius")).toDouble();
  const double pitch = thread.value(QStringLiteral("pitch")).toDouble();
  if (thread.value(QStringLiteral("modeled")).toBool() || !(radius > 0.0) || !(pitch > 0.0)) {
    return {};
  }
  // Where it runs: on the folded body, or where the Flat Pattern has it
  // (none where that has no place for the thread).
  const QJsonObject span = flat ? thread.value(QStringLiteral("flat")).toObject() : thread;
  if (span.isEmpty()) {
    return {};
  }
  const gp_Pnt start = pointFrom(span.value(QStringLiteral("start")));
  const gp_Pnt end = pointFrom(span.value(QStringLiteral("end")));
  const double length = start.Distance(end);
  if (length < Precision::Confusion()) {
    return {};
  }
  // A tapering taper pipe thread (mitcad#5137): its rings follow the cone
  // its crest was cut to, from the end it starts at, where its crest has
  // its start diameter (an internal thread's minor one, an external one's
  // major one), narrowing into a hole and widening along a shaft by `taper`
  // per length. Where the cone has reached the face, the crest is the face.
  const double taper = thread.value(QStringLiteral("taper")).toDouble();
  const bool internal = thread.value(QStringLiteral("internal")).toBool();
  const double startCrest =
      thread.value(internal ? QStringLiteral("start_minor_diameter") : QStringLiteral("start_major_diameter"))
          .toDouble() /
      2.0;
  const bool tapers = taper > 0.0 && startCrest > 0.0;
  const bool fromEnd = tapers && thread.value(QStringLiteral("taper_from_end")).toBool();
  const gp_Pnt first = fromEnd ? end : start;
  const gp_Dir axis(gp_Vec(first, fromEnd ? start : end));
  const int count = static_cast<int>(std::min(static_cast<double>(kMostRings), std::floor(length / pitch) + 1.0));
  std::vector<ThreadRing> rings;
  rings.reserve(static_cast<std::size_t>(count));
  for (int i = 0; i < count; ++i) {
    const double along = i * pitch;
    double at = radius;
    if (tapers) {
      at = internal ? std::max(startCrest - taper * along / 2.0, radius)
                    : std::min(startCrest + taper * along / 2.0, radius);
    }
    rings.push_back({first.Translated(gp_Vec(axis) * along), axis, at});
  }
  return rings;
}

ThreadRingSet::ThreadRingSet(const std::vector<ThreadRing>& rings) {
  corners.reserve(rings.size());
  for (const ThreadRing& ring : rings) {
    const int count = cornersOf(ring.radius);
    const gp_Ax2 frame(ring.center, ring.axis);
    const gp_Vec x(frame.XDirection());
    const gp_Vec y(frame.YDirection());
    for (int i = 0; i < count; ++i) {
      const double angle = kTurn * i / count;
      points.push_back(ring.center.Translated(x * (ring.radius * std::cos(angle)) + y * (ring.radius * std::sin(angle))));
    }
    corners.push_back(count);
  }
}

QStringList LinkedThreadRings::Request::uids() const {
  QStringList uids;
  uids.reserve(static_cast<qsizetype>(bodies.size()));
  for (const Body& body : bodies) {
    uids << body.uid;
  }
  return uids;
}

const LinkedThreadRings::Known* LinkedThreadRings::knownOf(const Body& body) const {
  const auto known = m_known.constFind(body.uid);
  const bool same = known != m_known.cend() && body.geometry && known->geometry.lock() == body.geometry;
  return same ? &known.value() : nullptr;
}

LinkedThreadRings::Request LinkedThreadRings::unknown(const std::vector<Body>& bodies) const {
  Request request;
  QSet<QString> asked;
  for (const Body& body : bodies) {
    if (knownOf(body) != nullptr || asked.contains(body.uid)) {
      continue;
    }
    asked.insert(body.uid);
    request.bodies.push_back(body);
  }
  return request;
}

void LinkedThreadRings::take(const Request& asked, const QJsonArray& threads) {
  struct Read {
    std::vector<ThreadRing> rings;
    int threads = 0;
  };
  QHash<QString, Read> read;
  for (const QJsonValue& value : threads) {
    const QJsonObject thread = value.toObject();
    std::vector<ThreadRing> rings = threadRings(thread);
    if (rings.empty()) {
      continue;
    }
    Read& body = read[thread.value(QStringLiteral("body")).toString()];
    std::move(rings.begin(), rings.end(), std::back_inserter(body.rings));
    ++body.threads;
  }
  for (const Body& body : asked.bodies) {
    Known known;
    known.geometry = body.geometry;
    if (const auto found = read.constFind(body.uid); found != read.cend()) {
      known.rings = std::make_shared<const ThreadRingSet>(found->rings);
      known.threads = found->threads;
      ++m_built;
    }
    m_known.insert(body.uid, known);
  }
}

std::vector<PlacedThreadRings> LinkedThreadRings::placed(const std::vector<Body>& bodies, int* threads) const {
  std::vector<PlacedThreadRings> placed;
  int count = 0;
  for (const Body& body : bodies) {
    const Known* known = knownOf(body);
    if (known == nullptr || !known->rings) {
      continue;
    }
    placed.push_back({known->rings, body.placement, body.whole});
    count += known->threads;
  }
  if (threads != nullptr) {
    *threads = count;
  }
  return placed;
}

void LinkedThreadRings::keepOnly(const std::function<bool(const QString& uid)>& keep) {
  for (auto known = m_known.begin(); known != m_known.end();) {
    known = keep(known.key()) ? std::next(known) : m_known.erase(known);
  }
}

} // namespace mitcad
