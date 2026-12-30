// SPDX-License-Identifier: MIT
#pragma once

// A drawing tool's value fields kept off the geometry the tool previews
// (mitcad#4283, GitHub mitcad/Mitcad#1439): a field placed on its
// dimension's value crosses the preview's curves when the geometry is small
// or turned (a rotated rectangle's sides), and then hides where the
// geometry is being laid down. Such a field moves outward, along its
// dimension's offset direction (away from what it measures), until it is
// clear, by at most a set distance; a field moved off its value's place is
// joined to it by a leader. View pixels throughout. Plain Qt Core: the
// app's unit tests take this file alone.

#include <array>
#include <functional>
#include <optional>
#include <vector>

#include <QLineF>
#include <QList>
#include <QPointF>
#include <QRectF>

namespace mitcad::sketch {

// What a field keeps clear of: the tool preview's curves (each a run of
// straight pieces, as the overlay draws them) and its points (the small
// squares drawn at them).
struct PreviewInk {
  std::vector<QLineF> segments;
  std::vector<QRectF> points;
};

// Room kept between a field and the preview, and how far a field moves
// for it at most, in field heights.
constexpr double kFieldInkPadding = 4.0;
constexpr double kFieldInkMoveLimit = 3.0;

// Whether `rect` crosses or holds a piece or a point of `ink`.
bool crossesInk(const QRectF& rect, const PreviewInk& ink);

// The field `shown` (its whole rectangle, its buttons included) as far
// along `outward` (the direction away from what its value measures) as it
// must go for it, grown by `padding` on every side, to cross nothing of
// `ink`, and no further than `limit`: `shown` itself when it crosses
// nothing or `outward` has no direction, moved by `limit` when no place up
// to it is clear.
QRectF clearOfInk(const QRectF& shown, const QPointF& outward, const PreviewInk& ink, double padding,
                  double limit);

// The leader of a field to the place of its value (`valueAt`, where its
// dimension is drawn): from the point of the field's edge nearest to that
// place to the place. None while the field still covers its value's place:
// the field then lies on its dimension.
std::optional<QLineF> fieldLeader(const QRectF& field, const QPointF& valueAt);

// Sketch Dimension's value being placed (mitcad#4689, GitHub
// mitcad/Mitcad#1552): its box, centred on the pointer, kept off the
// second picks a click could make, so that the user sees what the click
// takes. Half the side of the square round the pointer that a moved box
// keeps clear of, besides `candidates`.
constexpr double kValuePointerClear = 8.0;

// The box `box` (on the pointer `pointer`) moved off `candidates` (the
// curves and points under or near it that a click would take as the
// second pick) and off the pointer's square, along `outward` (the
// dimension's offset direction), as clearOfInk moves a field, by at most
// `limit`. None while no candidate crosses `box` grown by `padding`, or
// while `outward` has no direction: the box then stays on the pointer.
std::optional<QRectF> valueClearOfPicks(const QRectF& box, const QPointF& pointer, const QPointF& outward,
                                        const PreviewInk& candidates, double padding, double limit);

// The leader from a value box moved off the pointer to the pointer
// (mitcad#4689): fieldLeader's, stopped at the pointer's square
// (kValuePointerClear) so that it does not cross what the pointer is
// over. None while the box covers the pointer or touches its square.
std::optional<QLineF> pointerLeader(const QRectF& box, const QPointF& pointer);

// Where a value field or the dimension value editor may lie (mitcad#6950,
// GitHub mitcad/Mitcad#1983): inside `area` (the view below the rows of
// cards at its top), off the cards floating over it. A docked view has no
// cards: its whole area.
struct FieldRoom {
  QRectF area;
  std::vector<QRectF> cards;
};

// Room kept between a field and a card.
constexpr double kFieldCardGap = 4.0;

// Whether the whole of `box` is in the room.
bool inRoom(const QRectF& box, const FieldRoom& room);

// `box` moved into `bounds`; a box larger than them keeps its top left
// corner inside.
QRectF insideOf(QRectF box, const QRectF& bounds);

// Whether a place is taken by something else a field keeps off (the
// pointer, another field, the preview).
using PlaceTaken = std::function<bool(const QRectF&)>;

// The cost of moving `row` to `moved`: how far, a move against `away` (from
// the pointer to where the field belongs; none without a direction) up to
// twice that.
double moveCost(const QRectF& row, const QRectF& moved, const QPointF& away);

// The place nearest `row` (by moveCost) in the room and not `taken`: `row`
// itself when it is one. None when the search finds none.
std::optional<QRectF> nearestPlace(const QRectF& row, const QPointF& away, const FieldRoom& room,
                                   const PlaceTaken& taken);

// The place of `row` in the room: the nearest one by the first of `taken`
// that leaves one, else by the cards alone. Where the room has no place for
// the whole row, its first `lead` pixels (its label and its text) are in
// the room and the rest (its buttons) is what a card covers; a room without
// one for them either keeps the row's top left corner in its area.
QRectF placeInRoom(const QRectF& row, double lead, const QPointF& away, const FieldRoom& room,
                   const std::vector<PlaceTaken>& taken);

// The width of the widest box `height` tall that has a place in the room;
// 0 when none has.
double widestPlace(double height, const FieldRoom& room);

// A value field may always grow this wide where the view has the place: a
// third of a view 960 px wide. A parameter's name with the buttons and an
// operation behind it fits (mitcad#6950).
constexpr int kFieldGrowth = 320;

// How wide a value field may grow with its text: a third of the view
// (mitcad#1724), in a narrow view kFieldGrowth, and never wider than
// `widest`, the widest place it has (widestPlace).
int grownFieldLimit(int viewWidth, int widest);

// Point Alignment's cues in the view (mitcad#7600, GitHub
// mitcad/Mitcad#2055), as the overlay draws them and as the value fields
// keep off them (SketchController::alignmentCues): where the acquired
// points are marked, and the dashed guides, each a run of straight pieces.
// Only what shows: a released point or a guide no longer drawn is none.
struct AlignmentCues {
  std::vector<QPointF> sources;
  std::vector<QList<QPointF>> guides;

  bool empty() const { return sources.empty() && guides.empty(); }
};

// An acquired point's mark: a level and a plumb stroke through it, from
// kSourceGap (the point's own marker stays clear) to kSourceArm off it.
constexpr double kSourceArm = 9.0;
constexpr double kSourceGap = 4.0;
std::array<QLineF, 4> sourceStrokes(const QPointF& at);

// What a field keeps clear of to leave the marks readable (each the square
// its strokes span), and the marks and the guides.
PreviewInk sourceInk(const AlignmentCues& cues);
PreviewInk cueInk(const AlignmentCues& cues);

// clearOfInk off the preview and the cues: the nearest place along
// `outward` clear of `preview`, the marks and the guides, else of `preview`
// and the marks, else clearOfInk's for `preview` alone.
QRectF clearOfInkAndCues(const QRectF& shown, const QPointF& outward, const PreviewInk& preview,
                         const AlignmentCues& cues, double padding, double limit);

// A field's last check, once the view's edge, the other fields, the pointer
// and the cards have placed it: `placed` itself when it is off the cues;
// else the nearest place (by moveCost, whole pixels) in the room, not
// `taken` (the pointer, the other fields) and off the cues. It crosses the
// preview only where `placed` does and no place off it is found. Where no
// place is clear of the marks and the guides, one clear of the marks; none
// either: `placed`. At most `limit` from `onValue` (the field on its
// value), or from `placed` when the rules before took it further than that.
QRectF recheckedOffCues(const QRectF& onValue, const QRectF& placed, const QPointF& away, const FieldRoom& room,
                        const PlaceTaken& taken, const PreviewInk& preview, const AlignmentCues& cues,
                        double limit);

} // namespace mitcad::sketch
