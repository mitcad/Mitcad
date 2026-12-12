// SPDX-License-Identifier: MIT
// A drawing tool's value fields kept off the geometry it previews
// (mitcad#4283, GitHub mitcad/Mitcad#1439): the 3-Point Rectangle's Height
// field of a small rectangle turned by 30 degrees lies over the rectangle's
// sides; it moves outward along its dimension's offset until it, with its
// padding, is clear, and then has a leader to its value's place. A large
// rectangle's field crosses nothing and stays on its value, without a
// leader; a field moved a pixel or two still covers its value and has none.
// View pixels, y down, as the overlay draws.
#include "UnitTests.hpp"
#include "sketch/FieldClearance.hpp"

#include <cmath>
#include <cstdio>
#include <optional>

#include <QLineF>
#include <QPointF>
#include <QRectF>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_field_clearance.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

constexpr double kPi = 3.14159265358979323846;
// A value field with its fx and step buttons, as tall as the view's ones.
constexpr double kFieldWidth = 130.0;
constexpr double kFieldHeight = 26.0;
constexpr double kLimit = kFieldInkMoveLimit * kFieldHeight;

// The base's direction, 30 degrees up from the view's x axis.
const QPointF kAlong(std::cos(kPi / 6.0), -std::sin(kPi / 6.0));
// Square to it, to the side the rectangle is drawn on.
const QPointF kAcross(-kAlong.y(), kAlong.x());

struct Turned {
  PreviewInk ink;
  QPointF heightMiddle; // the middle of the side the Height field measures
};

// A rectangle from `a`, its base `length` along kAlong and its height
// across it: its four sides, as the tool previews them.
Turned rectangle(const QPointF& a, double length, double height) {
  const QPointF b = a + kAlong * length;
  const QPointF c = b + kAcross * height;
  const QPointF d = a + kAcross * height;
  Turned r;
  r.ink.segments = {QLineF(a, b), QLineF(b, c), QLineF(c, d), QLineF(d, a)};
  r.heightMiddle = (b + c) / 2.0;
  return r;
}

// The Height field where the tool places its value: 68 px from its side,
// towards the base's start (the rectangle drawn to that side of it).
QRectF heightField(const Turned& r, QPointF* valueAt) {
  *valueAt = r.heightMiddle - kAlong * 68.0;
  return QRectF(valueAt->x() - kFieldWidth / 2.0, valueAt->y() - kFieldHeight / 2.0, kFieldWidth, kFieldHeight);
}

QRectF padded(const QRectF& rect) {
  return rect.adjusted(-kFieldInkPadding, -kFieldInkPadding, kFieldInkPadding, kFieldInkPadding);
}

void smallRotatedTests() {
  // 50 x 50 px: the field over the base's start side.
  const Turned r = rectangle(QPointF(400.0, 300.0), 50.0, 50.0);
  QPointF valueAt;
  const QRectF field = heightField(r, &valueAt);
  CHECK(crossesInk(field, r.ink));
  const QPointF outward = valueAt - r.heightMiddle;
  const QRectF clear = clearOfInk(field, outward, r.ink, kFieldInkPadding, kLimit);
  // Clear, with its padding, by the nearest place along the offset.
  CHECK(!crossesInk(padded(clear), r.ink));
  const QPointF moved = clear.center() - field.center();
  const double distance = std::hypot(moved.x(), moved.y());
  CHECK(distance > 1.0 && distance <= kLimit);
  // Along the offset, outward.
  const double across = moved.x() * outward.y() - moved.y() * outward.x();
  CHECK(std::abs(across) < 1e-6 * distance * std::hypot(outward.x(), outward.y()));
  CHECK(moved.x() * outward.x() + moved.y() * outward.y() > 0.0);
  CHECK(crossesInk(padded(clear.translated(-moved / distance)), r.ink));
  // Off its value: a leader from the field's nearest edge to it.
  const std::optional<QLineF> leader = fieldLeader(clear, valueAt);
  CHECK(leader.has_value());
  if (leader) {
    CHECK(leader->p2() == valueAt);
    CHECK(clear.adjusted(-1e-9, -1e-9, 1e-9, 1e-9).contains(leader->p1()));
    CHECK(!clear.contains(valueAt));
    const bool onEdge = std::abs(leader->p1().x() - clear.left()) < 1e-9 ||
                        std::abs(leader->p1().x() - clear.right()) < 1e-9 ||
                        std::abs(leader->p1().y() - clear.top()) < 1e-9 ||
                        std::abs(leader->p1().y() - clear.bottom()) < 1e-9;
    CHECK(onEdge);
  }
}

void largeTests() {
  // 300 x 200 px: the field inside it, clear of its sides; with its
  // padding it touches the side it measures, so it moves a pixel at most,
  // still over its value.
  const Turned r = rectangle(QPointF(200.0, 500.0), 300.0, 200.0);
  QPointF valueAt;
  const QRectF field = heightField(r, &valueAt);
  CHECK(!crossesInk(field, r.ink));
  const QRectF placed = clearOfInk(field, valueAt - r.heightMiddle, r.ink, kFieldInkPadding, kLimit);
  CHECK(!crossesInk(padded(placed), r.ink));
  const QPointF moved = placed.center() - field.center();
  CHECK(std::hypot(moved.x(), moved.y()) < 1.5);
  CHECK(!fieldLeader(placed, valueAt).has_value());
}

void nudgedTests() {
  // A 2-Point Rectangle's Height field 68 px right of its upright side:
  // half as wide as it is plus the padding, it crosses that side by a pixel
  // and moves by that much, still over its value: no leader.
  PreviewInk ink;
  ink.segments = {QLineF(QPointF(300.0, 100.0), QPointF(300.0, 400.0))};
  const QPointF valueAt(368.0, 250.0);
  const QRectF field(valueAt.x() - kFieldWidth / 2.0, valueAt.y() - kFieldHeight / 2.0, kFieldWidth, kFieldHeight);
  CHECK(!crossesInk(field, ink));
  CHECK(crossesInk(padded(field), ink));
  const QRectF placed = clearOfInk(field, QPointF(68.0, 0.0), ink, kFieldInkPadding, kLimit);
  CHECK(!crossesInk(padded(placed), ink));
  CHECK(placed.left() - field.left() > 0.0 && placed.left() - field.left() <= 2.0);
  CHECK(std::abs(placed.top() - field.top()) < 1e-9);
  CHECK(!fieldLeader(placed, valueAt).has_value());
}

void limitTests() {
  // Ink all along the way: moved by the limit, no further.
  PreviewInk ink;
  ink.segments = {QLineF(QPointF(0.0, 300.0), QPointF(1000.0, 300.0))};
  for (int i = 1; i <= 20; ++i) {
    const double x = 500.0 + 10.0 * i;
    ink.segments.emplace_back(QPointF(x, 0.0), QPointF(x, 600.0));
  }
  const QRectF field(450.0, 287.0, kFieldWidth, kFieldHeight);
  const QRectF placed = clearOfInk(field, QPointF(1.0, 0.0), ink, kFieldInkPadding, kLimit);
  CHECK(std::abs(placed.left() - (field.left() + kLimit)) < 1e-9);
  CHECK(std::abs(placed.top() - field.top()) < 1e-9);
  // Without a direction: where it was.
  CHECK(clearOfInk(field, QPointF(), ink, kFieldInkPadding, kLimit) == field);
  // A preview point counts as its little square.
  PreviewInk point;
  point.points = {QRectF(497.0, 297.0, 6.0, 6.0)};
  CHECK(crossesInk(field, point));
  CHECK(!crossesInk(field.translated(0.0, -40.0), point));
}

} // namespace

int sketchFieldClearanceTests() {
  failures = 0;
  smallRotatedTests();
  largeTests();
  nudgedTests();
  limitTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchFieldClearanceTests);
