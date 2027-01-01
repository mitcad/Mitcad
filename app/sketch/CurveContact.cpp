// SPDX-License-Identifier: MIT
#include "CurveContact.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

namespace mitcad::sketch {

namespace {

// Touching, and on a curve or a point: as tangentCandidates (SketchSnap.cpp).
constexpr double kTouchOn = 1e-6;

struct Round {
  V2 center;
  double radius = 0.0;
};

// How two circles come nearest to touching: outside each other or one inside
// the other, the place, and how far they are off it.
struct Touch {
  V2 at;
  double gap = 0.0;
  bool outside = false;
};

std::optional<Touch> touchOf(const Round& made, const Round& other) {
  const V2 way = other.center - made.center;
  const double d = norm(way);
  if (d <= kTouchOn) {
    return std::nullopt; // concentric
  }
  const V2 u = way / d;
  const double outside = std::abs(d - (made.radius + other.radius));
  const double inside = std::abs(d - std::abs(other.radius - made.radius));
  Touch touch;
  touch.outside = outside <= inside;
  touch.gap = std::min(outside, inside);
  // Inside the other circle it touches on the side away from its center.
  const bool within = !touch.outside && made.radius < other.radius;
  touch.at = made.center + u * (within ? -made.radius : made.radius);
  return touch;
}

bool isTarget(const CurveData& c, const QSet<QString>& skip) {
  return c.isCircular() && c.axis.isEmpty() && c.curve.radius > 0.0 && !skip.contains(c.id);
}

bool onCurve(const Curve2& curve, const V2& p) { return dist(curve.nearest(p), p) <= kTouchOn; }

// The circles about `s.a` that touch `other`.
void byRadius(const ContactSearch& s, const Round& other, std::vector<Round>& found) {
  const double d = dist(s.a, other.center);
  found.push_back({s.a, std::abs(d - other.radius)});
  found.push_back({s.a, d + other.radius});
}

// The circles through `s.a` with their center along `s.b` that touch
// `other`: |a + b r - C| = R + r outside, |R - r| inside.
void byRay(const ContactSearch& s, const Round& other, std::vector<Round>& found) {
  const V2 n = unit(s.b);
  const V2 w = s.a - other.center;
  if (std::abs(norm(w) - other.radius) <= kTouchOn) {
    // From the other curve itself: only along its normal there.
    if (s.turns) {
      const V2 normal = unit(w);
      found.push_back({s.a + normal * s.drawn.radius, s.drawn.radius});
      found.push_back({s.a - normal * s.drawn.radius, s.drawn.radius});
    }
    return;
  }
  const double power = other.radius * other.radius - dot(w, w);
  for (const double side : {1.0, -1.0}) {
    const double below = 2.0 * (dot(n, w) - side * other.radius);
    if (std::abs(below) > 1e-12 * std::max(1.0, other.radius)) {
      const double r = power / below;
      found.push_back({s.a + n * r, r});
    }
  }
}

// The circles through `s.a` and `s.b` that touch `other`.
void byChord(const ContactSearch& s, const Round& other, std::vector<Round>& found) {
  const double h = dist(s.a, s.b) / 2.0;
  if (h <= kTouchOn) {
    return;
  }
  const bool aOn = std::abs(dist(s.a, other.center) - other.radius) <= kTouchOn;
  const bool bOn = std::abs(dist(s.b, other.center) - other.radius) <= kTouchOn;
  if (aOn && bOn) {
    return; // it crosses the other there, or is the same circle
  }
  if (aOn || bOn) {
    // Touching at that point: the center on the other's normal there.
    const V2 on = aOn ? s.a : s.b;
    const V2 chord = on - (aOn ? s.b : s.a);
    const V2 normal = unit(on - other.center);
    const double along = dot(normal, chord);
    if (std::abs(along) > 1e-12 * h) {
      const double t = -dot(chord, chord) / (2.0 * along);
      found.push_back({on + normal * t, std::abs(t)});
    }
    return;
  }
  // The center is m + n s, the radius sqrt(h^2 + s^2). Squaring
  // |m + n s - C| = |R +- r| twice gives a quadratic in s.
  const V2 m = (s.a + s.b) / 2.0;
  const V2 n = perp(unit(s.b - s.a));
  const V2 w = m - other.center;
  const double q = dot(n, w);
  const double k = dot(w, w) - other.radius * other.radius - h * h;
  const double a = 4.0 * (q * q - other.radius * other.radius);
  const double b = 4.0 * k * q;
  const double c = k * k - 4.0 * other.radius * other.radius * h * h;
  const auto add = [&](double along) { found.push_back({m + n * along, std::hypot(h, along)}); };
  if (std::abs(a) <= 1e-12 * other.radius * other.radius) {
    if (b != 0.0) {
      add(-c / b);
    }
    return;
  }
  const double root = b * b - 4.0 * a * c;
  if (root < 0.0) {
    return;
  }
  const double sum = -0.5 * (b + (b < 0.0 ? -std::sqrt(root) : std::sqrt(root)));
  add(sum / a);
  if (sum != 0.0) {
    add(c / sum);
  }
}

// The places of the circle that touch `other`, on the line of the centers.
void byMove(const ContactSearch& s, const Round& other, std::vector<Round>& found) {
  const V2 way = s.drawn.center - other.center;
  if (norm(way) <= kTouchOn) {
    return;
  }
  const double r = s.drawn.radius;
  found.push_back({other.center + unit(way) * (other.radius + r), r});
  found.push_back({other.center + unit(way) * std::abs(other.radius - r), r});
}

std::vector<Round> solutions(const ContactSearch& s, const Round& other) {
  std::vector<Round> found;
  switch (s.family) {
  case ContactFamily::Radius: byRadius(s, other, found); break;
  case ContactFamily::Ray: byRay(s, other, found); break;
  case ContactFamily::Chord: byChord(s, other, found); break;
  case ContactFamily::Move: byMove(s, other, found); break;
  }
  return found;
}

// How far the drawn curve is off the solution: the gap to the other curve,
// and how far the circle leaves the pointer.
double offsetOf(const ContactSearch& s, const Round& other, const Round& solved, bool outside) {
  if (s.family == ContactFamily::Move) {
    return dist(solved.center, s.drawn.center);
  }
  const double d = dist(s.drawn.center, other.center);
  const double touching = outside ? s.drawn.radius + other.radius : std::abs(other.radius - s.drawn.radius);
  double offset = std::abs(d - touching);
  if (s.pointer) {
    offset = std::max(offset, std::abs(dist(*s.pointer, solved.center) - solved.radius));
  }
  if (s.turns) {
    // A turned diameter's far end.
    offset = std::max(offset, std::abs(cross(unit(s.b), solved.center - s.a)) * 2.0);
  }
  return offset;
}

std::optional<Curve2> shapeOf(const ContactSearch& s, const Round& solved, const V2& at) {
  if (s.shape) {
    return s.shape(solved.center, solved.radius, at);
  }
  if (s.family == ContactFamily::Move && s.drawn.type == Curve2::Type::Arc) {
    return Curve2::arc(solved.center, solved.radius, s.drawn.start, s.drawn.end);
  }
  return Curve2::circle(solved.center, solved.radius);
}

} // namespace

std::optional<CurveContact> tangentContact(const ContactSearch& search) {
  if (search.model == nullptr || !(search.tolerance > 0.0)) {
    return std::nullopt;
  }
  std::vector<CurveContact> near;
  for (const CurveData& c : search.model->curves) {
    if (!isTarget(c, search.skip)) {
      continue;
    }
    const Round other{c.curve.center, c.curve.radius};
    std::vector<Round> taken;
    for (const Round& solved : solutions(search, other)) {
      // Too small to tell from a point, or its center from the other's.
      if (!std::isfinite(solved.radius) || !(solved.radius > search.tolerance) ||
          !(dist(solved.center, other.center) > search.tolerance)) {
        continue;
      }
      const auto touch = touchOf(solved, other);
      if (!touch || touch->gap > kTouchOn) {
        continue;
      }
      const double offset = offsetOf(search, other, solved, touch->outside);
      if (offset > search.tolerance) {
        continue;
      }
      // A size the grid gave stays, unless the pointer itself is nearer to
      // touching.
      const auto off = [&](const V2& center, double radius) {
        return std::abs(dist(*search.unrounded, center) - radius);
      };
      if (search.unrounded && offset > kTouchOn &&
          off(solved.center, solved.radius) >= off(search.drawn.center, search.drawn.radius)) {
        continue;
      }
      if (search.keep && c.id != search.picked &&
          std::abs(dist(*search.keep, solved.center) - solved.radius) > kTouchOn) {
        continue;
      }
      const auto same = [&](const Round& r) { return dist(r.center, solved.center) <= kTouchOn; };
      if (std::any_of(taken.begin(), taken.end(), same)) {
        continue;
      }
      const auto made = shapeOf(search, solved, touch->at);
      if (!made || !onCurve(*made, touch->at) || !onCurve(c.curve, touch->at)) {
        continue;
      }
      taken.push_back(solved);
      near.push_back({c.id, touch->at, *made, offset});
    }
  }
  const auto only = [&near](const auto& fits) -> std::optional<CurveContact> {
    if (std::count_if(near.begin(), near.end(), fits) != 1) {
      return std::nullopt;
    }
    return *std::find_if(near.begin(), near.end(), fits);
  };
  if (!search.picked.isEmpty()) {
    const auto picked = [&](const CurveContact& c) { return c.curve == search.picked; };
    if (std::any_of(near.begin(), near.end(), picked)) {
      near.erase(std::remove_if(near.begin(), near.end(), [&](const CurveContact& c) { return !picked(c); }),
                 near.end());
    }
  }
  if (near.size() == 1) {
    return near.front();
  }
  return only([](const CurveContact& c) { return c.offset <= kTouchOn; });
}

std::vector<CurveContact> curveContacts(const SketchModel& model, const Curve2& made, const QSet<QString>& skip) {
  std::vector<CurveContact> contacts;
  if (!(made.radius > 0.0) || (made.type != Curve2::Type::Circle && made.type != Curve2::Type::Arc)) {
    return contacts;
  }
  for (const CurveData& c : model.curves) {
    if (!isTarget(c, skip)) {
      continue;
    }
    const auto touch = touchOf({made.center, made.radius}, {c.curve.center, c.curve.radius});
    if (touch && touch->gap <= kTouchOn && onCurve(made, touch->at) && onCurve(c.curve, touch->at)) {
      contacts.push_back({c.id, touch->at, made, touch->gap});
    }
  }
  return contacts;
}

QSet<QString> contactsHeld(const SketchModel& model, const QString& curve) {
  QSet<QString> held{curve};
  for (const ConstraintData& k : model.constraints) {
    if (k.refs.contains(curve) &&
        (k.type == QStringLiteral("tangent") || k.type == QStringLiteral("concentric"))) {
      for (const QString& ref : k.refs) {
        held.insert(ref);
      }
    }
  }
  return held;
}

QJsonObject contactTangent(const QString& other, const QString& made) {
  return {{QStringLiteral("type"), QStringLiteral("tangent")},
          {QStringLiteral("a"), other},
          {QStringLiteral("b"), made}};
}

} // namespace mitcad::sketch
