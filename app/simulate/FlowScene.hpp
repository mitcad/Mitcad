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
#include <vector>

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

struct FlowScene {
  std::vector<FlowArrow> arrows;
  std::vector<FlowLine> lines;
  std::vector<FlowMark> marks;
  // The legend card's lines while no body is colored: what the arrows or
  // lines are ("Liquid relative to the blade"). With colored bodies the
  // legend is the colors' and these lines stand under it. One legend always.
  QString title;
  QStringList legend;

  bool empty() const { return arrows.empty() && lines.empty() && marks.empty(); }
  // Whether the lines carry values: their colors then need the scale.
  bool coloredLines() const;
  // "Simulation scene: Pump1 2 arrows [Inlet 24°; Outlet 21°], 0 lines, 0
  // marks", "Simulation scene: none": the log line the UI tests read.
  QString log(const QString& study) const;
};

// An arrow's length that is seen well on a body of the size `extent` (its
// box's diagonal, mm) for a value from 0 to `most`: a third of the extent at
// the most, never shorter than a tenth of it.
double arrowLength(double value, double most, double extent);

} // namespace mitcad::simulate
