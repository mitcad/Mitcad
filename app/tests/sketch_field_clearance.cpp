// SPDX-License-Identifier: MIT
// A drawing tool's value fields kept off the geometry it previews
// (mitcad#4283, GitHub mitcad/Mitcad#1439): the 3-Point Rectangle's Height
// field of a small rectangle turned by 30 degrees lies over the rectangle's
// sides; it moves outward along its dimension's offset until it, with its
// padding, is clear, and then has a leader to its value's place. A field
// under a card over the view or past the view's edge moves to the nearest
// place off them (mitcad#6950). Point Alignment's marks and dashed guides
// stay readable as well (mitcad#7600, GitHub mitcad/Mitcad#2055). View
// pixels, y down, as the overlay draws.
#include "UnitTests.hpp"
#include "sketch/FieldClearance.hpp"

#include <cmath>
#include <cstdio>
#include <optional>
#include <vector>

#include <QLineF>
#include <QList>
#include <QPointF>
#include <QRectF>
#include <QSizeF>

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

// Sketch Dimension's value box on the pointer (mitcad#4689, GitHub
// mitcad/Mitcad#1552): with one line picked, a sketch point under the
// pointer, or under the box beside it, is a second pick the click would
// take; the box moves up, along the line's length dimension's offset, off
// the point and the pointer's square, with a leader that stops short of
// the pointer. Over empty space, or with only far points, the box stays on
// the pointer.
void valueTests() {
  const QPointF pointer(300.0, 200.0);
  const QRectF box(pointer.x() - 30.0, pointer.y() - 10.0, 60.0, 20.0);
  const double limit = kFieldInkMoveLimit * box.height();
  const QPointF up(0.0, -1.0);
  const auto pointAt = [](const QPointF& at) { return QRectF(at.x() - 4.0, at.y() - 4.0, 8.0, 8.0); };
  const QRectF pointerSquare(pointer.x() - kValuePointerClear, pointer.y() - kValuePointerClear,
                             2.0 * kValuePointerClear, 2.0 * kValuePointerClear);
  const auto padded = [](const QRectF& rect) {
    return rect.adjusted(-kFieldInkPadding, -kFieldInkPadding, kFieldInkPadding, kFieldInkPadding);
  };
  for (const QPointF& at : {pointer, pointer + QPointF(20.0, 0.0)}) {
    PreviewInk candidate;
    candidate.points = {pointAt(at)};
    const std::optional<QRectF> moved = valueClearOfPicks(box, pointer, up, candidate, kFieldInkPadding, limit);
    CHECK(moved.has_value());
    if (!moved) {
      continue;
    }
    CHECK(!crossesInk(padded(*moved), candidate));
    CHECK(!padded(*moved).intersects(pointerSquare));
    CHECK(std::abs(moved->left() - box.left()) < 1e-9);
    CHECK(moved->top() < box.top());
    CHECK(box.top() - moved->top() <= limit + 1e-9);
    // The nearest clear place: a pixel less still touches the square.
    CHECK(padded(moved->translated(0.0, 1.0)).intersects(pointerSquare));
    const std::optional<QLineF> leader = pointerLeader(*moved, pointer);
    CHECK(leader.has_value());
    if (leader) {
      CHECK(std::abs(leader->p1().y() - moved->bottom()) < 1e-9);
      CHECK(std::abs(QLineF(leader->p2(), pointer).length() - kValuePointerClear) < 1e-9);
    }
  }
  // A curve under the box, crossing it: moved as well.
  PreviewInk line;
  line.segments = {QLineF(QPointF(250.0, 205.0), QPointF(350.0, 205.0))};
  CHECK(valueClearOfPicks(box, pointer, up, line, kFieldInkPadding, limit).has_value());
  // Empty space, a point far off, no direction: on the pointer.
  CHECK(!valueClearOfPicks(box, pointer, up, PreviewInk{}, kFieldInkPadding, limit).has_value());
  PreviewInk far;
  far.points = {pointAt(pointer + QPointF(120.0, 0.0))};
  CHECK(!valueClearOfPicks(box, pointer, up, far, kFieldInkPadding, limit).has_value());
  PreviewInk under;
  under.points = {pointAt(pointer)};
  CHECK(!valueClearOfPicks(box, pointer, QPointF(), under, kFieldInkPadding, limit).has_value());
  // A box on the pointer has no leader.
  CHECK(!pointerLeader(box, pointer).has_value());
}

// The view's room beside a card at the left and one at the right, below a
// row of cards at the top (mitcad#6950).
FieldRoom cardRoom() {
  FieldRoom room;
  room.area = QRectF(0.0, 60.0, 1200.0, 740.0);
  room.cards = {QRectF(12.0, 80.0, 300.0, 400.0), QRectF(888.0, 80.0, 300.0, 600.0)};
  return room;
}

// The report's field (mitcad#6950): half under the left card on its value.
void cardTests() {
  const FieldRoom room = cardRoom();
  const std::vector<PlaceTaken> none;
  const QRectF away(500.0, 300.0, kFieldWidth, kFieldHeight);
  CHECK(inRoom(away, room));
  CHECK(placeInRoom(away, 80.0, QPointF(), room, none) == away);
  // To the side of the card, no further, at the same height.
  const QRectF left(250.0, 300.0, kFieldWidth, kFieldHeight);
  CHECK(!inRoom(left, room));
  CHECK(placeInRoom(left, 80.0, QPointF(), room, none) == QRectF(316.0, 300.0, kFieldWidth, kFieldHeight));
  const QRectF right(850.0, 300.0, kFieldWidth, kFieldHeight);
  CHECK(placeInRoom(right, 80.0, QPointF(), room, none) == QRectF(754.0, 300.0, kFieldWidth, kFieldHeight));
  // Past the view's edge below the card, and above the top row's bottom.
  CHECK(placeInRoom(QRectF(-40.0, 600.0, kFieldWidth, kFieldHeight), 80.0, QPointF(), room, none) ==
        QRectF(0.0, 600.0, kFieldWidth, kFieldHeight));
  CHECK(placeInRoom(QRectF(500.0, 20.0, kFieldWidth, kFieldHeight), 80.0, QPointF(), room, none) ==
        QRectF(500.0, 60.0, kFieldWidth, kFieldHeight));
  // What takes the place beside the card moves it on, still in the room.
  const QRectF other(316.0, 290.0, kFieldWidth, kFieldHeight);
  const PlaceTaken taken = [&other](const QRectF& box) { return box.intersects(other); };
  const std::optional<QRectF> beside = nearestPlace(left, QPointF(), room, taken);
  CHECK(beside.has_value());
  if (beside) {
    CHECK(inRoom(*beside, room));
    CHECK(!taken(*beside));
    CHECK(moveCost(left, *beside, QPointF()) < 120.0);
  }
  // No place that is not taken: off the cards all the same.
  const PlaceTaken everywhere = [](const QRectF&) { return true; };
  CHECK(!nearestPlace(left, QPointF(), room, everywhere).has_value());
  const std::vector<PlaceTaken> all{everywhere};
  CHECK(placeInRoom(left, 80.0, QPointF(), room, all) == QRectF(316.0, 300.0, kFieldWidth, kFieldHeight));
  // A move towards the pointer costs up to twice its length.
  CHECK(std::abs(moveCost(away, away.translated(10.0, 0.0), QPointF(-1.0, 0.0)) - 20.0) < 1e-9);
  CHECK(std::abs(moveCost(away, away.translated(10.0, 0.0), QPointF(1.0, 0.0)) - 10.0) < 1e-9);
}

// A room too narrow for the whole field keeps its text part in sight, its
// buttons under the card (mitcad#6950).
void narrowRoomTests() {
  const std::vector<PlaceTaken> none;
  FieldRoom room;
  room.area = QRectF(0.0, 0.0, 500.0, 200.0);
  room.cards = {QRectF(0.0, 0.0, 200.0, 200.0), QRectF(300.0, 0.0, 200.0, 200.0)};
  CHECK(std::abs(widestPlace(kFieldHeight, room) - 92.0) < 1e-9);
  const QRectF field(150.0, 80.0, kFieldWidth, kFieldHeight);
  const QRectF placed = placeInRoom(field, 80.0, QPointF(), room, none);
  CHECK(placed == QRectF(204.0, 80.0, kFieldWidth, kFieldHeight));
  CHECK(inRoom(QRectF(placed.topLeft(), QSizeF(80.0, kFieldHeight)), room));
  // Again from there: it stays.
  CHECK(placeInRoom(placed, 80.0, QPointF(), room, none) == placed);
  // Not even its text fits: in the view.
  CHECK(room.area.contains(placeInRoom(field, 120.0, QPointF(), room, none)));
  // The widest place may be above or below a card; without cards it is the
  // whole view, as in the Docked layout.
  CHECK(std::abs(widestPlace(kFieldHeight, cardRoom()) - 1200.0) < 1e-9);
  FieldRoom docked;
  docked.area = QRectF(0.0, 0.0, 900.0, 600.0);
  CHECK(std::abs(widestPlace(kFieldHeight, docked) - 900.0) < 1e-9);
  CHECK(placeInRoom(QRectF(-60.0, 100.0, kFieldWidth, kFieldHeight), 80.0, QPointF(), docked, none) ==
        QRectF(0.0, 100.0, kFieldWidth, kFieldHeight));
}

// The report's line (mitcad#7600): started 108 px to the right of an
// acquired point, its end 86 px plumb above the point; the Length field on
// its value lies over the point's mark and the guide's lower end. It moves
// outward, clear of both, no further than the limit; without the cues it
// lies where the line alone puts it.
void reportedCueTests() {
  const QPointF source(300.0, 400.0);
  const QPointF start = source + QPointF(108.0, 0.0);
  const QPointF end = source + QPointF(0.0, -86.0);
  PreviewInk line;
  line.segments = {QLineF(start, end)};
  AlignmentCues cues;
  cues.sources = {source};
  cues.guides.push_back(QList<QPointF>{source, end});
  const QPointF along = end - start;
  const QPointF outward = QPointF(along.y(), -along.x()) * (36.0 / std::hypot(along.x(), along.y()));
  const QPointF valueAt = (start + end) / 2.0 + outward;
  const QRectF field(valueAt.x() - kFieldWidth / 2.0, valueAt.y() - kFieldHeight / 2.0, kFieldWidth, kFieldHeight);
  // The mark counts as a whole, its open middle (the point) too, and each
  // stroke the overlay draws lies in it.
  CHECK(crossesInk(QRectF(source.x() - 1.0, source.y() - 1.0, 2.0, 2.0), sourceInk(cues)));
  for (const QLineF& stroke : sourceStrokes(source)) {
    CHECK(sourceInk(cues).points.front().contains(stroke.p1()) && sourceInk(cues).points.front().contains(stroke.p2()));
  }
  const QRectF alone = clearOfInk(field, outward, line, kFieldInkPadding, kLimit);
  CHECK(crossesInk(alone, sourceInk(cues)));
  const QRectF clear = clearOfInkAndCues(field, outward, line, cues, kFieldInkPadding, kLimit);
  CHECK(!crossesInk(padded(clear), cueInk(cues)));
  CHECK(!crossesInk(padded(clear), line));
  CHECK(QLineF(field.center(), clear.center()).length() <= kLimit);
  CHECK(clearOfInkAndCues(field, outward, line, AlignmentCues{}, kFieldInkPadding, kLimit) == alone);
}

// A field over the middle of a guide, far from its point, whose way outward
// runs along the guide: beside it, for a plumb and a level guide; and one
// where two guides cross. A place the pointer or another field takes stays
// theirs.
void guideTests() {
  FieldRoom room;
  room.area = QRectF(0.0, 0.0, 1200.0, 800.0);
  const QPointF middle(500.0, 300.0);
  const QRectF field(middle.x() - kFieldWidth / 2.0, middle.y() - kFieldHeight / 2.0, kFieldWidth, kFieldHeight);
  const QList<QPointF> plumb{QPointF(500.0, 600.0), QPointF(500.0, 100.0)};
  const QList<QPointF> level{QPointF(900.0, 300.0), QPointF(100.0, 300.0)};
  struct Case {
    std::vector<QList<QPointF>> guides;
    QPointF outward;
  };
  const std::vector<Case> cases{{{plumb}, QPointF(0.0, -1.0)}, {{level}, QPointF(1.0, 0.0)},
                                {{plumb, level}, QPointF(0.0, -1.0)}};
  for (const Case& each : cases) {
    AlignmentCues cues;
    cues.guides = each.guides;
    for (const QList<QPointF>& guide : each.guides) {
      cues.sources.push_back(guide.front());
    }
    const QRectF first = clearOfInkAndCues(field, each.outward, PreviewInk{}, cues, kFieldInkPadding, kLimit);
    const QRectF placed =
        recheckedOffCues(field, first, each.outward, room, PlaceTaken(), PreviewInk{}, cues, kLimit);
    CHECK(!crossesInk(padded(placed), cueInk(cues)));
    CHECK(QLineF(field.center(), placed.center()).length() <= kLimit);
    const PlaceTaken everywhere = [](const QRectF&) { return true; };
    CHECK(recheckedOffCues(field, field, each.outward, room, everywhere, PreviewInk{}, cues, kLimit) == field);
  }
}

// A view too narrow for a place beside the guide: off its point's mark, over
// the guide. A field already off the cues stays where it is.
void narrowCueTests() {
  FieldRoom room;
  room.area = QRectF(0.0, 0.0, 160.0, 100.0);
  AlignmentCues cues;
  cues.sources = {QPointF(80.0, 80.0)};
  cues.guides.push_back(QList<QPointF>{QPointF(80.0, 80.0), QPointF(80.0, 0.0)});
  const QRectF field(15.0, 60.0, kFieldWidth, kFieldHeight);
  const QRectF placed =
      recheckedOffCues(field, field, QPointF(0.0, 1.0), room, PlaceTaken(), PreviewInk{}, cues, kLimit);
  CHECK(!crossesInk(padded(placed), sourceInk(cues)));
  CHECK(crossesInk(placed, cueInk(cues)));
  CHECK(inRoom(placed, room));
  cues.guides.clear();
  CHECK(recheckedOffCues(field, placed, QPointF(0.0, 1.0), room, PlaceTaken(), PreviewInk{}, cues, kLimit) == placed);
}

} // namespace

int sketchFieldClearanceTests() {
  failures = 0;
  smallRotatedTests();
  limitTests();
  valueTests();
  cardTests();
  narrowRoomTests();
  reportedCueTests();
  guideTests();
  narrowCueTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchFieldClearanceTests);
