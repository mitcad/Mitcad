// SPDX-License-Identifier: MIT
// A loudspeaker study without a window (mitcad#7998,
// app/command-notes/simulate-loudspeaker.md): the pages of Loudspeaker
// Results, each page's curves as a chart over frequency and its numbers as a
// table, what is not solved yet, the drivers, chambers and usual boxes in
// words, the solve's estimate and progress, a filter's parts, and the
// pictures as a results mesh. Plain Qt Core, read by the unit test
// loudspeaker_text.
#pragma once

#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../framework/NoteChart.hpp"
#include "../framework/NoteTable.hpp"
#include "ModeShapes.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// The pages of the Results panel's Show.
inline constexpr const char* kBoxPage = "box_response";
inline constexpr const char* kInsidePage = "air_and_walls";
inline constexpr const char* kOutsidePage = "radiation";
inline constexpr const char* kCrossoverPage = "crossover";

using LoudspeakerChoices = QVector<QPair<QString, QString>>;

// What a chart is made of. `results` is the simulation_results answer,
// `crossover` the loudspeaker_crossover one; `measured` a curve of a driver
// each, {"name", "points": [[Hz, dB or Ω, °]]}, to compare with.
struct LoudspeakerCurves {
  QJsonObject results;
  QJsonObject crossover;
  QJsonArray measuredLevel;
  QJsonArray measuredImpedance;
  // Of the level at an angle: up instead of to the side, and its degrees.
  bool vertical = false;
  double angle = 0.0;
};

// Whether a page has something to show: Box Response and Crossover whenever
// the box is found, the others once solved for the design as it is.
bool loudspeakerPageSolved(const QJsonObject& results, const QString& page);
// Why a page shows nothing, in words, and what to do about it; empty when it
// shows. `values` is the study's `loudspeaker`.
QString loudspeakerMissing(const QJsonObject& results, const QJsonObject& values, const QString& page);

// A page's curves to choose from, their keys and names (translated).
LoudspeakerChoices loudspeakerCurves(const QJsonObject& results, const QString& page);
// The curve `curve` of a page over the frequencies, the main line last. An
// unknown key gives the page's first curve. Empty where the page is not
// solved.
NoteChart loudspeakerChart(const LoudspeakerCurves& curves, const QString& page, const QString& curve,
                           const Units& units, ColorScale colors = ColorScale::BlueToViolet);
// A page's numbers, and its warnings and notes in words.
NoteTable loudspeakerNumbers(const LoudspeakerCurves& curves, const QString& page, const Units& units);
QStringList loudspeakerWarnings(const QJsonObject& results, const QString& page);
QStringList loudspeakerNotes(const QJsonObject& results, const QString& page);

// The drivers of a loudspeaker_box answer, a line each: what its front and rear
// open to, what it is when one is a passive radiator, and what of it was
// measured when something was. The chambers and ports found, then the usual
// boxes of one driver beside the design's own volume.
NoteTable loudspeakerDrivers(const QJsonObject& box);
NoteTable loudspeakerAir(const QJsonObject& box, const Units& units);
NoteTable loudspeakerSuggested(const QJsonObject& box, const QString& driver, const Units& units);
// "The box leaks …" as the model says it, and the place for a notice's
// `places`; both empty for a box that is found.
QString loudspeakerProblem(const QJsonObject& box);
QJsonArray loudspeakerProblemPlaces(const QJsonObject& box);
// The panel that mends a box that is not found: "drivers" when one is missing
// or its data are not enough, "crossover" when a driver is in none of its
// groups or a group's driver is gone, else "box".
QString loudspeakerRemedy(const QJsonObject& box);
// Why the crossover's curves are by Box Response though the study is to have a
// radiation; empty where it is solved for the design as it is.
QString loudspeakerBasisNote(const QJsonObject& results);
// What to do before a solve of several drivers without driver groups, which
// solves them as one; empty with groups or a single driver.
QString loudspeakerGroupsHint(const QJsonObject& box);

// "About 12 min on Radeon …, up to 6200 elements and 0.3 GB of memory."
QString loudspeakerEstimateText(const QJsonObject& estimate);
// The solve's progress in the status line; empty while it has none.
QString loudspeakerSolvingText(const QString& study, const QJsonObject& progress);
// The end of a solve in the status line: whole, or stopped with what stays.
QString loudspeakerSolvedText(const QString& study, const QJsonObject& answer);

// The parts of filter `filter` of way `way` in a loudspeaker_crossover
// answer: "0.9 mH, 6.96 µF". And the numbers of such a text, in the order
// typed ("0.82 mH; 6,8" gives 0.82 and 6.8); none of a text with nothing but
// spaces, and `ok` false when something in it is no number above zero.
QString filterPartsText(const QJsonObject& crossover, int way, int filter);
std::vector<double> partValues(const QString& text, bool* ok);
// The angles of a text, each as one a number is read from: apart by spaces,
// semicolons, or commas with a space after them ("−30°, 7,5; 15" gives "-30",
// "7.5" and "15").
QStringList anglesTyped(const QString& text);

// A picture (loudspeaker_picture's answer) as a mesh of the view: the
// chambers with their litres, a sound pressure as its level (dB) or, when it
// is played, as the pressure at a phase (Pa), the walls' movement (µm) on
// their shape moved so far that it is seen. `box` gives the ports drawn
// beside the chambers. `motion` is what plays it; empty: a still picture.
// `view` is the legend's {"fixed", "min", "max", "bands"} in the shown unit;
// a played pressure keeps its own range, the same to both sides of zero.
struct LoudspeakerPicture {
  ResultsMesh mesh;
  ModeAnimation motion;
};
LoudspeakerPicture loudspeakerPicture(const QJsonObject& answer, const QJsonObject& box, bool played,
                                      const Units& units, ColorScale colors, const QJsonObject& view = {});
// The driver a pick belongs to: the occurrence among `drivers` that `place` is
// or lies in, however deep; "" when it is in none of them. Occurrences as the
// model names them, "O1/O4".
QString driverPlace(const QStringList& drivers, const QString& place);
// The driver group a filter's row names, by its number from 0, once group
// `removed` is taken out: the same group, "" when it was that one.
QString groupAfterRemoval(const QString& group, int removed);
// A picture's value at its point nearest to `at` (mm), as a probe; without a
// value farther than `reach` from every point.
ResultsProbe loudspeakerProbe(const ResultsMesh& mesh, const QString& name, const QJsonArray& at, double reach);

// "Loudspeaker results of Loudspeaker1: vented box, tuning 41.8 Hz, 3 dB down
// at 44.2 Hz; air and walls solved; radiation 24 of 41": the UI tests' line.
QString loudspeakerLog(const QString& study, const QJsonObject& results);

} // namespace mitcad::simulate
