// SPDX-License-Identifier: MIT
// An airflow study in the app without a window (mitcad#6076,
// app/COMMANDS.md "The Simulate workspace: External Flow"): the streamlines and
// the vortices as `simulation_flow_lines` and `simulation_vortices` give
// them, the dots that move along the lines, the wind's directions, where a
// probe stands off the body it was clicked on, and the words of what a
// solve will take, how far it is and how it ended. Plain Qt Core, read by
// the unit test airflow_results.
#pragma once

#include <array>
#include <optional>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "FlowScene.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

using AirPoint = std::array<double, 3>;

// A streamline: its points (three numbers each, mm), the air's speed at
// each (m/s) and when the air passes it (s, from the first point).
struct AirflowLine {
  std::vector<float> points;
  std::vector<float> speeds;
  std::vector<float> times;

  int size() const { return static_cast<int>(speeds.size()); }
};

// The lines of a `simulation_flow_lines` answer; one whose arrays do not
// agree, or of a single point, is left out.
std::vector<AirflowLine> airflowLines(const QJsonObject& answer);

// The lines for the view (ResultsMesh::scene): with `speed` each point's
// value is the air's speed in that unit, without it they are plain.
std::vector<FlowLine> airflowSceneLines(const std::vector<AirflowLine>& lines, const QuantityUnit* speed);

// The vortices' surfaces of a `simulation_vortices` answer: none when its
// arrays do not agree.
struct AirflowVortices {
  std::vector<float> points;  // three numbers each, mm
  std::vector<float> values;  // the air's speed at each, m/s
  std::vector<int> triangles; // three points each

  bool empty() const { return triangles.empty(); }
  int count() const { return static_cast<int>(triangles.size() / 3); }
};
AirflowVortices airflowVortices(const QJsonObject& answer);

// The lowest and the highest of the lines' speeds and of `more` (a
// section's or the vortices' values), m/s; none without any.
struct AirflowRange {
  double low = 0.0;
  double high = 0.0;
};
std::optional<AirflowRange> airflowSpeeds(const std::vector<AirflowLine>& lines, const std::vector<float>& more);

// What the view draws of an airflow beside its colored surface and lines
// (ResultsMesh::airflow, view/AirflowOverlay.cpp): the vortices see-through,
// by the air's speed on the legend's colors or plain, and the dots moving
// along the lines while `animate` is on.
struct AirflowPicture {
  AirflowVortices vortices;
  std::vector<AirflowLine> lines;
  bool colored = false; // the vortices' values are in the legend's unit
  bool animate = false;
  double dotStep = 0.0; // seconds between two dots

  // "Simulation airflow picture: Airflow1 40 lines, 1200 vortex triangles,
  // moving", "Simulation airflow picture: none": the UI tests' line.
  QString log(const QString& study) const;
};

// The dots that move with the air (Animate): on each line the places the
// air reaches `step` seconds apart, all of them `phase` (0 to 1) of a step
// on, so that phase 1 looks as phase 0 does. Three numbers each.
std::vector<float> airflowDots(const std::vector<AirflowLine>& lines, double step, double phase);
// How long one picture of the moving dots stays (ms) when the last one took
// `drawnMs` to draw: 40, or three times the drawing on a computer that draws
// slowly, so that the window keeps most of its time for the user's input.
qint64 airflowDotPause(qint64 drawnMs);
// How far a picture's dots are on from the last one's, `sinceMs` after it,
// in the phase of airflowDots: a step in half a second, at most a quarter
// of a step at once, so that the eye sees which way they move.
double airflowDotAdvance(qint64 sinceMs);
// The seconds between two dots: a twelfth of the time the air takes along
// the middle one of the lines by their times. 0 without lines.
double airflowDotStep(const std::vector<AirflowLine>& lines);

// The wind's direction as the panel chooses it: "x", "-x", "y", "-y", "z",
// "-z" along an axis of the design, else empty (Custom).
QString windAxis(const QJsonArray& direction);
// The other way round; zeros for an unknown name.
QJsonArray windVector(const QString& axis);
// The vector with length 1; none when it has no length or is no vector.
std::optional<AirPoint> windUnit(const QJsonArray& direction);
// Where the wind's arrow stands, its tip half an arrow ahead of the box
// from `low` to `high` against the wind, and its length: a third of the
// box's diagonal.
struct WindArrow {
  AirPoint tip{};
  AirPoint direction{};
  double length = 0.0;
};
std::optional<WindArrow> windArrow(const QJsonArray& direction, const AirPoint& low, const AirPoint& high);

// A probe `distance` off the surface: from `at` along the outward normal of
// the triangle nearest to it. `points` three numbers each, `triangles`
// three points each, counter-clockwise from outside, the first `count`
// triangles only (a section's come after them). `at` itself without any.
AirPoint probeOffSurface(const AirPoint& at, double distance, const std::vector<float>& points,
                         const std::vector<int>& triangles, int count);

// The caption of the arrow of the flow toward the bodies, from the study's
// `airflow`: the fluid and its speed, "Air 10 m/s", "Water 2 m/s", and
// "Flow 2 m/s" for one given by its density and viscosity. The space before
// the unit is a nonbreaking one.
QString flowCaption(const QJsonObject& flow, const Units& units);

// A size in memory with a nonbreaking space: "210 MB", "2.7 GB".
QString memoryText(double bytes);
// A count of cells as the estimate says it: whole thousands from ten
// thousand on, tenths of a million from a million, whole millions from ten.
double cellsShown(double cells);

// What a solve will take (`simulation_airflow_estimate`): "3,100,000 cells
// of 0.31 mm, 0.7 GB of memory" and "At most 5 min on CPU", or that the
// time is known after the first solve. Each line is one whole sentence of
// the catalogues.
QStringList airflowEstimateLines(const QJsonObject& estimate, const Units& units);
// The status line of a running solve, of its progress' `airflow`: "Solving
// ExternalFlow1: the flow has traveled 12 body lengths, drag 0.42 N, at most 3 min
// left". The drag and the time are left out until they are known; empty before
// the fluid moves.
QString airflowSolvingText(const QString& study, const QJsonObject& progress, const Units& units);
// How a solve ended and how sure its force is, from the results' `airflow`:
// "The drag settled: its last averages differ by 0.4 %.", the percent sign after
// a nonbreaking space.
QString airflowEndText(const QJsonObject& airflow);
// The log's line of a solve: "Simulation airflow of Airflow1: settled, drag
// 0.000264 N, checked, 34000 cells on CPU".
QString airflowLog(const QString& study, const QJsonObject& airflow);

// A probe's line in the Results panel from the `probe` of
// `simulation_results`: "P1: 12.3 m/s, -14.2 Pa", "P1: in a body or
// outside the flow solved".
QString airProbeText(const QString& name, const QJsonObject& probe, const QuantityUnit& speed,
                     const QuantityUnit& pressure);

} // namespace mitcad::simulate
