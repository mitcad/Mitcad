// SPDX-License-Identifier: MIT
// The circle or arc that a drawn or dragged one comes to touch (mitcad#8098,
// GitHub mitcad/Mitcad#2111): the reported circle inside another, every way a
// tool or a drag can still change its curve against a circle and an arc, on
// both sides, and what is left out. The tools themselves run in
// tools/ui-sketch-contact-tangent-test.sh.
#include "UnitTests.hpp"
#include "sketch/CurveContact.hpp"

#include <cmath>
#include <cstdio>
#include <optional>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "curve_contact.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

void add(SketchModel& model, const char* id, const Curve2& curve) {
  CurveData c;
  c.id = QLatin1String(id);
  c.type = curve.type == Curve2::Type::Arc ? QStringLiteral("arc") : QStringLiteral("circle");
  c.curve = curve;
  model.curves.push_back(c);
}

bool sameAt(const V2& a, const V2& b) { return dist(a, b) <= 1e-9; }

// Whether the found curve touches the circle of `other`, inside or outside,
// at the place it says.
bool touches(const std::optional<CurveContact>& found, const Curve2& other, bool outside) {
  if (!found) {
    return false;
  }
  const double r = found->made.radius;
  const double apart = outside ? other.radius + r : std::abs(other.radius - r);
  return std::abs(dist(found->made.center, other.center) - apart) <= 1e-9 &&
         std::abs(dist(found->at, other.center) - other.radius) <= 1e-9 &&
         std::abs(dist(found->at, found->made.center) - r) <= 1e-9;
}

// A circle about `center` sized to `pointer`, as Center Diameter Circle and a
// dragged rim.
ContactSearch sized(const SketchModel& model, const V2& center, const V2& pointer, double tolerance = 0.6) {
  ContactSearch s;
  s.model = &model;
  s.a = center;
  s.drawn = Curve2::circle(center, dist(center, pointer));
  s.pointer = pointer;
  s.tolerance = tolerance;
  return s;
}

void radiusTests() {
  // As reported: a circle of diameter 100 about the origin, a new one about
  // (0, 10) sized near the top: diameter 80, touching inside at (0, 50).
  SketchModel model;
  const Curve2 big = Curve2::circle(V2{}, 50.0);
  add(model, "c1", big);
  auto found = tangentContact(sized(model, V2{0.0, 10.0}, V2{0.2, 49.6}));
  CHECK(touches(found, big, false));
  CHECK(found && found->curve == QStringLiteral("c1") && sameAt(found->at, V2{0.0, 50.0}));
  CHECK(found && std::abs(found->made.radius - 40.0) <= 1e-9);
  // Farther off than the tolerance, and the same place zoomed out.
  CHECK(!tangentContact(sized(model, V2{0.0, 10.0}, V2{0.0, 49.0})));
  CHECK(tangentContact(sized(model, V2{0.0, 10.0}, V2{0.0, 49.0}, 1.2)).has_value());
  // Outside, off the axes; and around the other circle.
  found = tangentContact(sized(model, V2{60.0, 45.0}, V2{60.0, 69.7}));
  CHECK(touches(found, big, true) && sameAt(found->at, V2{40.0, 30.0}));
  CHECK(touches(tangentContact(sized(model, V2{60.0, 45.0}, V2{60.0, -79.8})), big, false));
  // Across the other circle, about its center, and related already.
  CHECK(!tangentContact(sized(model, V2{60.0, 45.0}, V2{60.0, 85.0})));
  CHECK(!tangentContact(sized(model, V2{}, V2{50.1, 0.0})));
  ContactSearch held = sized(model, V2{0.0, 10.0}, V2{0.0, 49.8});
  held.skip.insert(QStringLiteral("c1"));
  CHECK(!tangentContact(held));
  // A place picked elsewhere on the circle stays on it; on the top itself
  // the picked place is the contact.
  ContactSearch kept = sized(model, V2{0.0, 10.0}, V2{39.8, 10.0});
  kept.keep = V2{39.8, 10.0};
  CHECK(!tangentContact(kept));
  kept = sized(model, V2{0.0, 10.0}, V2{0.0, 50.0});
  kept.keep = V2{0.0, 50.0};
  CHECK(touches(tangentContact(kept), big, false));
  // A place on the grid keeps the size it gives (W-173): the reported circle
  // of diameter 40 beside a slot's end, 1.6 mm off touching it. It touches
  // when the pointer itself is nearer to that, or the grid's circle does.
  SketchModel slot;
  const Curve2 slotEnd = Curve2::circle(V2{60.0, 60.0}, 10.0);
  add(slot, "c1", slotEnd);
  ContactSearch grid = sized(slot, V2{30.0, 50.0}, V2{50.0, 50.0}, 2.0);
  grid.unrounded = V2{50.2, 49.8};
  CHECK(!tangentContact(grid));
  grid.unrounded = V2{51.5, 50.2};
  CHECK(touches(tangentContact(grid), slotEnd, true));
  grid = sized(model, V2{0.0, 10.0}, V2{0.0, 50.0});
  grid.unrounded = V2{0.3, 47.0};
  CHECK(touches(tangentContact(grid), big, false));
  // Two circles within the tolerance: none, unless the pointer is on one.
  add(model, "c2", Curve2::circle(V2{0.0, 80.2}, 30.0));
  ContactSearch two = sized(model, V2{0.0, 10.0}, V2{0.0, 50.1});
  CHECK(!tangentContact(two));
  two.picked = QStringLiteral("c2");
  found = tangentContact(two);
  CHECK(found && found->curve == QStringLiteral("c2") && sameAt(found->at, V2{0.0, 50.2}));
  // An arc is touched where it runs, its end included, not beyond it.
  SketchModel arcs;
  add(arcs, "c1", Curve2::arc(V2{}, 50.0, 0.0, kPi / 2.0));
  CHECK(tangentContact(sized(arcs, V2{0.0, 10.0}, V2{0.0, 49.8})).has_value());
  CHECK(tangentContact(sized(arcs, V2{6.0, 8.0}, V2{30.0, 39.8})).has_value());
  CHECK(!tangentContact(sized(arcs, V2{-6.0, 8.0}, V2{-30.0, 39.8})));
}

void throughPointsTests() {
  SketchModel model;
  const Curve2 big = Curve2::circle(V2{}, 50.0);
  add(model, "c1", big);
  // 2-Point Circle: the diameter's direction stays, inside and outside.
  const auto diameter = [&model](const V2& a, const V2& p) {
    ContactSearch s;
    s.model = &model;
    s.family = ContactFamily::Ray;
    s.a = a;
    s.b = p - a;
    s.turns = true;
    s.drawn = Curve2::circle((a + p) / 2.0, dist(a, p) / 2.0);
    s.pointer = p;
    s.tolerance = 0.6;
    return tangentContact(s);
  };
  auto found = diameter(V2{0.0, -20.0}, V2{0.0, 49.7});
  CHECK(touches(found, big, false) && std::abs(found->made.radius - 35.0) <= 1e-9);
  found = diameter(V2{90.0, 0.0}, V2{50.3, 0.0});
  CHECK(touches(found, big, true) && std::abs(found->made.radius - 20.0) <= 1e-9);
  // From the circle itself: turned square to it.
  found = diameter(V2{30.0, 40.0}, V2{42.2, 55.9});
  CHECK(touches(found, big, true) && sameAt(found->at, V2{30.0, 40.0}));
  CHECK(!diameter(V2{30.0, 40.0}, V2{60.0, 40.0}));

  // 3-Point Circle and 3-Point Arc: through both ends, off the axes, and at
  // an end that lies on the circle.
  const auto bent = [&model](const V2& a, const V2& b, const V2& p, bool arc) {
    ContactSearch s;
    s.model = &model;
    s.family = ContactFamily::Chord;
    s.a = a;
    s.b = b;
    const V2 center = circumcenter(a, b, p).value_or(V2{});
    const auto through = [a, b](const V2& c, double r) {
      // Counter-clockwise from `b` to `a`.
      return std::optional<Curve2>(Curve2::arc(c, r, angleOf(b - c), angleOf(a - c)));
    };
    s.drawn = arc ? *through(center, dist(center, p)) : Curve2::circle(center, dist(center, p));
    if (arc) {
      s.shape = [through](const V2& c, double r, const V2&) { return through(c, r); };
    }
    s.pointer = p;
    s.tolerance = 0.6;
    return tangentContact(s);
  };
  for (const bool arc : {false, true}) {
    found = bent(V2{-20.0, 30.0}, V2{20.0, 30.0}, V2{0.0, 49.7}, arc);
    CHECK(touches(found, big, false) && sameAt(found->at, V2{0.0, 50.0}));
  }
  // The circle also touches below the chord, where the arc does not run.
  CHECK(touches(bent(V2{-20.0, -30.0}, V2{20.0, -30.0}, V2{0.0, -49.7}, false), big, false));
  CHECK(!bent(V2{-20.0, -30.0}, V2{20.0, -30.0}, V2{0.0, -49.7}, true));
  found = bent(V2{70.0, 0.0}, V2{70.0, 40.0}, V2{46.9, 20.0}, false);
  CHECK(touches(found, big, true));
  found = bent(V2{0.0, 50.0}, V2{0.0, 70.0}, V2{10.2, 60.0}, false);
  CHECK(touches(found, big, true) && sameAt(found->at, V2{0.0, 50.0}));

  // A Tangent Arc leaving (-60, -60) level: its end meets the circle.
  ContactSearch leaving;
  leaving.model = &model;
  leaving.family = ContactFamily::Ray;
  leaving.a = V2{-60.0, -60.0};
  leaving.b = V2{0.0, 1.0};
  leaving.drawn = Curve2::arc(V2{-60.0, -38.5}, 21.5, -kPi / 2.0, 0.5);
  leaving.tolerance = 0.6;
  leaving.shape = [](const V2& c, double r, const V2& at) {
    return std::optional<Curve2>(Curve2::arc(c, r, -kPi / 2.0, angleOf(at - c)));
  };
  found = tangentContact(leaving);
  CHECK(touches(found, big, true) && sameAt(found->made.endPoint(), found->at));
  CHECK(found && sameAt(found->made.startPoint(), leaving.a));
}

void moveTests() {
  // An arc moved at its radius against an arc: outside, inside, and where
  // either of them does not run.
  SketchModel model;
  const Curve2 quarter = Curve2::arc(V2{}, 50.0, 0.0, kPi / 2.0);
  add(model, "c1", quarter);
  const auto moved = [&model](const Curve2& drawn) {
    ContactSearch s;
    s.model = &model;
    s.family = ContactFamily::Move;
    s.drawn = drawn;
    s.tolerance = 0.6;
    return tangentContact(s);
  };
  auto found = moved(Curve2::arc(V2{42.3, 56.4}, 20.0, kPi, 1.5 * kPi));
  CHECK(touches(found, quarter, true) && sameAt(found->made.center, V2{42.0, 56.0}));
  found = moved(Curve2::arc(V2{17.85, 23.8}, 20.0, 0.0, kPi));
  CHECK(touches(found, quarter, false) && sameAt(found->at, V2{30.0, 40.0}));
  CHECK(!moved(Curve2::arc(V2{42.3, 56.4}, 20.0, 0.0, kPi / 2.0)));
  CHECK(!moved(Curve2::arc(V2{-42.3, 56.4}, 20.0, 1.5 * kPi, kTwoPi)));
  // What the drop takes: the arc as it lies, only when it touches there.
  CHECK(curveContacts(model, Curve2::arc(V2{42.0, 56.0}, 20.0, kPi, 1.5 * kPi)).size() == 1);
  CHECK(curveContacts(model, Curve2::arc(V2{42.1, 56.0}, 20.0, kPi, 1.5 * kPi)).empty());
  // A Tangent of the sketch leaves its other curve out.
  ConstraintData tangent;
  tangent.type = QStringLiteral("tangent");
  tangent.refs << QStringLiteral("c1") << QStringLiteral("c5");
  model.constraints.push_back(tangent);
  CHECK(contactsHeld(model, QStringLiteral("c5")).contains(QStringLiteral("c1")));
  CHECK(!contactsHeld(model, QStringLiteral("c7")).contains(QStringLiteral("c1")));
}

} // namespace

int curveContactTests() {
  failures = 0;
  radiusTests();
  throughPointsTests();
  moveTests();
  return failures;
}

MITCAD_UNIT_TEST(curveContactTests);
