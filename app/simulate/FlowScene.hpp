// SPDX-License-Identifier: MIT
// What a flow study draws in the view beside its colored bodies, or instead
// of them (mitcad#6074, mitcad#6075, mitcad#6076, mitcad#6077): arrows with
// captions (a propeller's thrust, how the liquid meets a pump's blade),
// lines (streamlines in one plain color or colored by a value) and marked
// points (a center of gravity, a neutral point). It is part of the results
// in the view (ResultsMesh::scene), so the study's eye, Hide Results, a tab
// change and Undo treat it as they treat the colors. Plain Qt Core; drawn by
// view/FlowSceneOverlay.cpp, read by the unit test flow_study.
#pragma once

#include <array>
#include <cstddef>
#include <functional>
#include <optional>
#include <vector>

#include <QPointF>
#include <QSizeF>
#include <QString>
#include <QStringList>

namespace mitcad::simulate {

using FlowPoint3 = std::array<double, 3>; // mm, the design's coordinates

// An arrow from `from` to `to`, its head at `to`, with a caption beside it.
struct FlowArrow {
  FlowPoint3 from{};
  FlowPoint3 to{};
  QString caption;
  // A thin line without a head: what an arrow is compared with (a blade's
  // own direction at its edge).
  bool reference = false;
  // The caption stands at the arrow's tail: its head points at a body (the
  // wind).
  bool captionAtTail = false;
};

// A line through its points in order. `values`: one for each point, colored
// on the legend's scale; none: the plain color of flow lines.
struct FlowLine {
  std::vector<FlowPoint3> points;
  std::vector<double> values;
};

// A marked point with its caption.
struct FlowMark {
  enum class Kind { Ball, Ring };
  Kind kind = Kind::Ball;
  FlowPoint3 at{};
  QString caption;
};

// A shown text as the log has it, with ordinary spaces for the nonbreaking
// ones between numbers and units: the UI tests read the log.
QString loggedText(QString text);

// How the scene's lines are drawn (mitcad#8145): how wide (pixels, as the
// view's other lines), how opaque from 0 to 1, and whether arrowheads along
// them point where the flow goes.
struct FlowLineLook {
  double width = 1.5;
  double opacity = 1.0;
  bool arrows = false;
};

struct FlowScene {
  std::vector<FlowArrow> arrows;
  std::vector<FlowLine> lines;
  FlowLineLook look;
  // The path a chart of the panel is read along, its points in order; its
  // start is one of `marks`.
  std::vector<FlowPoint3> path;
  // Where the path's points are on the bodies at rest, when it is drawn on
  // their deformed shape; none otherwise.
  std::vector<FlowPoint3> pathAtRest;
  std::vector<FlowMark> marks;
  // The legend card's lines while no body is colored: what the arrows or
  // lines are ("Liquid relative to the blade"). With colored bodies the
  // legend is the colors' and these lines stand under it. One legend always.
  QString title;
  QStringList legend;

  bool empty() const { return arrows.empty() && lines.empty() && marks.empty() && path.empty(); }
  // The path and its start's mark at `share` of the way from the bodies at rest
  // (0) to where they are drawn (1): an animation's picture. Stays where it is
  // without pathAtRest.
  void movePath(double share);
  // Whether the lines carry values: their colors then need the scale.
  bool coloredLines() const;
  // "Simulation scene: Pump1 2 arrows [Inlet 24°; Outlet 21°], 0 lines, 0
  // marks", "Simulation scene: none": the log line the UI tests read. A look
  // of the lines that is not the usual one and a path come last: "…, 1 marks
  // [Start], width 3, opacity 40 %, arrowheads, path of 12 points".
  QString log(const QString& study) const;
};

// Where the view shows a point, in its pixels with y down; none behind the
// eye.
using FlowSeen = std::function<std::optional<QPointF>(const FlowPoint3&)>;

// An arrowhead's length and half its width in pixels, for a line of `width`:
// always wider than its line. And how far apart along a line they stand.
struct FlowHeadSize {
  double length = 0.0;
  double radius = 0.0;
  double spacing = 0.0;
};
FlowHeadSize flowHeadSize(double width);

// An arrowhead on a line: its middle, the way it points (length 1), its line's
// place in the list and the line's value there.
struct FlowHead {
  FlowPoint3 at{};
  FlowPoint3 along{};
  std::size_t line = 0;
  double value = 0.0;
};

// The arrowheads along the lines as a view of the size `view` shows them:
// `spacing` pixels apart on a line, a line shorter than that with one in its
// middle, and never nearer than half of it to another line's, however many lines
// there are. Made anew when the view has turned or zoomed.
std::vector<FlowHead> flowHeads(const std::vector<FlowLine>& lines, const FlowSeen& seen, const QSizeF& view,
                                double spacing);

// A straight piece of a line with the values at its ends.
struct FlowPiece {
  FlowPoint3 from{};
  FlowPoint3 to{};
  double fromValue = 0.0;
  double toValue = 0.0;
};

// The line in pieces that meet where a view draws each half of `width`
// (pixels) beyond both its ends: laid short by as much, so that a see-through
// line is not drawn twice where they meet.
std::vector<FlowPiece> flowPieces(const FlowLine& line, const FlowSeen& seen, double width);

// An arrow's length that is seen well on a body of the size `extent` (its
// box's diagonal, mm) for a value from 0 to `most`: a third of the extent at
// the most, never shorter than a tenth of it.
double arrowLength(double value, double most, double extent);

} // namespace mitcad::simulate
