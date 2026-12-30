// SPDX-License-Identifier: MIT
// A vibration study's answers in words, tables and charts (mitcad#6852,
// app/COMMANDS.md "The Simulate workspace: vibration studies"): what the
// simulation_results query says of the largest values, of the peaks named by
// mode and of the curves over the frequencies, for the Vibration tab's
// panels. Lengths and stresses in the design's units, accelerations in g.
// Plain Qt Core; read by the unit test vibration_results.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QVector>

#include "../framework/NoteChart.hpp"
#include "../framework/NoteTable.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// A curve's quantity as the queries name it: "stress", "displacement",
// "acceleration", and of a random shaking "displacement_density",
// "acceleration_density".

// A frequency with its unit: "209 Hz", "1250 Hz".
QString frequencyText(double frequency);

// "Mode 1" of an answer's `mode`; empty for null (no natural frequency).
QString modeText(const QJsonValue& mode);

// The peaks to choose from, "Mode 1: 209 Hz" by its place in `peaks`; a peak
// of no mode by its frequency alone.
QVector<QPair<QString, QString>> peakChoices(const QJsonArray& peaks);

// The largest stress, displacement and acceleration, from the results'
// `vibration`: each with its frequency, the mode and the body; of a random
// shaking the root mean square of each and three times it.
NoteTable vibrationNumbers(const QJsonObject& vibration, const Units& units);

// Each body's largest stress, its frequency and safety factor; empty for one
// body, whose numbers are those of vibrationNumbers.
NoteTable vibrationBodies(const QJsonObject& vibration, const Units& units);

// The peaks, each named by its mode: its frequency, stress (where the peaks
// have one: the whole bodies'), displacement and acceleration.
NoteTable peakTable(const QJsonArray& peaks, const Units& units);

// A quantity of `curve` over its frequencies, both axes in powers of ten,
// a ring at each of the peaks with its mode's name. Empty without points.
NoteChart responseChart(const QJsonObject& curve, const QString& quantity, const QJsonArray& peaks,
                        const Units& units);

// What damping is usual for what kind of part, then what the study's own
// materials damp by themselves (mitcad#7998): half the loss factor of each of
// `materials` (the study's `body_materials`) that has one, each material once.
NoteTable usualDamping(const QJsonArray& materials = {});

// Whether a study shakes at random, from its `vibration`.
bool shakesAtRandom(const QJsonObject& vibration);

} // namespace mitcad::simulate
