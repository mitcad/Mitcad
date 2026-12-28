// SPDX-License-Identifier: MIT
// How far a study's meshing is, in words: see MeshingText.hpp.
#include "MeshingText.hpp"

#include <algorithm>
#include <cmath>
#include <iterator>

#include <QCoreApplication>
#include <QLocale>

namespace mitcad::simulate {

namespace {

// Each line is one whole sentence of the catalogues (mitcad#6941), never put
// together from translated pieces: a language orders and inflects each as it
// needs. A count of elements is %Ln, Qt's plural forms with the digits grouped.

// The sentences of one step of the mesher, by the model's name of it.
struct StepLines {
  const char* step;
  const char* line;
  const char* round;        // with the step's round; null for a step without rounds
  const char* percent;      // once one of several bodies is done
  const char* percentRound; // both
};

// The sentences of one kind of meshing.
struct Lines {
  const char* start;  // no body is being meshed yet
  StepLines steps[9]; // the last one is for a step without words
};

// Generate Mesh.
constexpr Lines kMeshing{
    //: %1 the study.
    QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1…"),
    {
        {"surface",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2, reading the surface…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2%, %3, reading the surface…"),
         nullptr},
        {"surface_sizing",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2, dividing the surface…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2%, %3, dividing the surface…"),
         nullptr},
        {"fill",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2, filling the volume…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2%, %3, filling the volume…"),
         nullptr},
        {"sizing",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2, sizing the elements…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2%, %3, sizing the elements…"),
         nullptr},
        {"refine",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2, refining the elements…"),
         //: %1 the study, %2 the body being meshed, %3 the round of the step.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2, refining the elements, round %3…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2%, %3, refining the elements…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed, %4 the round.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2%, %3, refining the elements, round %4…")},
        {"improve",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2, improving the elements…"),
         //: %1 the study, %2 the body being meshed, %3 the round of the step.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2, improving the elements, round %3…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2%, %3, improving the elements…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed, %4 the round.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2%, %3, improving the elements, round %4…")},
        {"fit",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2, fitting the elements to the surface…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2%, %3, fitting the elements to the surface…"),
         nullptr},
        {"smooth",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2, smoothing the elements…"),
         //: %1 the study, %2 the body being meshed, %3 the round of the step.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2, smoothing the elements, round %3…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2%, %3, smoothing the elements…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed, %4 the round.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2%, %3, smoothing the elements, round %4…")},
        {"",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Meshing %1: %2%, %3…"),
         nullptr},
    }};

// Generate Mesh with sizes that ask for more elements than Qt's plural forms
// can count.
constexpr Lines kMeshingMoreThan{
    //: %1 the study.
    QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s)…"),
    {
        {"surface",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2, reading the surface…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2%, %3, reading the surface…"),
         nullptr},
        {"surface_sizing",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2, dividing the surface…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2%, %3, dividing the surface…"),
         nullptr},
        {"fill",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2, filling the volume…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2%, %3, filling the volume…"),
         nullptr},
        {"sizing",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2, sizing the elements…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2%, %3, sizing the elements…"),
         nullptr},
        {"refine",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2, refining the elements…"),
         //: %1 the study, %2 the body being meshed, %3 the round of the step.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, more than %Ln element(s): %2, refining the elements, round %3…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2%, %3, refining the elements…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed, %4 the round.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, more than %Ln element(s): %2%, %3, refining the elements, round %4…")},
        {"improve",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2, improving the elements…"),
         //: %1 the study, %2 the body being meshed, %3 the round of the step.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, more than %Ln element(s): %2, improving the elements, round %3…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, more than %Ln element(s): %2%, %3, improving the elements…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed, %4 the round.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, more than %Ln element(s): %2%, %3, improving the elements, round %4…")},
        {"fit",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, more than %Ln element(s): %2, fitting the elements to the surface…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, more than %Ln element(s): %2%, %3, fitting the elements to the surface…"),
         nullptr},
        {"smooth",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2, smoothing the elements…"),
         //: %1 the study, %2 the body being meshed, %3 the round of the step.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, more than %Ln element(s): %2, smoothing the elements, round %3…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, more than %Ln element(s): %2%, %3, smoothing the elements…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed, %4 the round.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, more than %Ln element(s): %2%, %3, smoothing the elements, round %4…")},
        {"",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, more than %Ln element(s): %2%, %3…"),
         nullptr},
    }};

// Generate Mesh of a large mesh that is estimated.
constexpr Lines kMeshingAbout{
    //: %1 the study.
    QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s)…"),
    {
        {"surface",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2, reading the surface…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2%, %3, reading the surface…"),
         nullptr},
        {"surface_sizing",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2, dividing the surface…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2%, %3, dividing the surface…"),
         nullptr},
        {"fill",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2, filling the volume…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2%, %3, filling the volume…"),
         nullptr},
        {"sizing",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2, sizing the elements…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2%, %3, sizing the elements…"),
         nullptr},
        {"refine",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2, refining the elements…"),
         //: %1 the study, %2 the body being meshed, %3 the round of the step.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, about %Ln element(s): %2, refining the elements, round %3…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2%, %3, refining the elements…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed, %4 the round.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, about %Ln element(s): %2%, %3, refining the elements, round %4…")},
        {"improve",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2, improving the elements…"),
         //: %1 the study, %2 the body being meshed, %3 the round of the step.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, about %Ln element(s): %2, improving the elements, round %3…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2%, %3, improving the elements…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed, %4 the round.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, about %Ln element(s): %2%, %3, improving the elements, round %4…")},
        {"fit",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, about %Ln element(s): %2, fitting the elements to the surface…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, about %Ln element(s): %2%, %3, fitting the elements to the surface…"),
         nullptr},
        {"smooth",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2, smoothing the elements…"),
         //: %1 the study, %2 the body being meshed, %3 the round of the step.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, about %Ln element(s): %2, smoothing the elements, round %3…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2%, %3, smoothing the elements…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed, %4 the round.
         QT_TRANSLATE_N_NOOP("SimulationMesh",
                             "Meshing %1, about %Ln element(s): %2%, %3, smoothing the elements, round %4…")},
        {"",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_N_NOOP("SimulationMesh", "Meshing %1, about %Ln element(s): %2%, %3…"),
         nullptr},
    }};

// Solve while it meshes.
constexpr Lines kSolving{
    //: %1 the study.
    QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing…"),
    {
        {"surface",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2, reading the surface…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2%, %3, reading the surface…"),
         nullptr},
        {"surface_sizing",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2, dividing the surface…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2%, %3, dividing the surface…"),
         nullptr},
        {"fill",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2, filling the volume…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2%, %3, filling the volume…"),
         nullptr},
        {"sizing",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2, sizing the elements…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2%, %3, sizing the elements…"),
         nullptr},
        {"refine",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2, refining the elements…"),
         //: %1 the study, %2 the body being meshed, %3 the round of the step.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2, refining the elements, round %3…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2%, %3, refining the elements…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed, %4 the round.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2%, %3, refining the elements, round %4…")},
        {"improve",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2, improving the elements…"),
         //: %1 the study, %2 the body being meshed, %3 the round of the step.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2, improving the elements, round %3…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2%, %3, improving the elements…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed, %4 the round.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2%, %3, improving the elements, round %4…")},
        {"fit",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2, fitting the elements to the surface…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2%, %3, fitting the elements to the surface…"),
         nullptr},
        {"smooth",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2, smoothing the elements…"),
         //: %1 the study, %2 the body being meshed, %3 the round of the step.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2, smoothing the elements, round %3…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2%, %3, smoothing the elements…"),
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed, %4 the round.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2%, %3, smoothing the elements, round %4…")},
        {"",
         //: %1 the study, %2 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2…"),
         nullptr,
         //: %1 the study, %2 the percent of the bodies meshed, %3 the body being meshed.
         QT_TRANSLATE_NOOP("SimulationMesh", "Solving %1: meshing %2%, %3…"),
         nullptr},
    }};

// A count to the two digits that count.
double rounded(double count) {
  if (!(count > 0.0)) {
    return 0.0;
  }
  const double step = std::pow(10.0, std::max(0.0, std::floor(std::log10(count)) - 1.0));
  return std::round(count / step) * step;
}

// The line of `progress`; `elements` for the kinds that name a count, -1
// for the others.
QString meshingLine(const Lines& lines, const QString& study, const QJsonObject& progress, int elements = -1) {
  const auto sentence = [elements](const char* text) {
    return QCoreApplication::translate("SimulationMesh", text, nullptr, elements);
  };
  const QString body = progress.value(QStringLiteral("body")).toString();
  if (body.isEmpty()) {
    return sentence(lines.start).arg(study);
  }
  const QString step = progress.value(QStringLiteral("step")).toString();
  const StepLines* const last = std::end(lines.steps) - 1;
  const StepLines& of = *std::find_if(std::begin(lines.steps), last,
                                      [&step](const StepLines& known) { return step == QLatin1String(known.step); });
  const int round = progress.value(QStringLiteral("round")).toInt();
  const bool counts = round > 0 && of.round != nullptr;
  const int bodies = progress.value(QStringLiteral("bodies")).toInt();
  const int done = progress.value(QStringLiteral("done")).toInt();
  if (bodies > 0 && done > 0) {
    const QString percent = QString::number(qRound(100.0 * done / bodies));
    return counts ? sentence(of.percentRound).arg(study, percent, body, QString::number(round))
                  : sentence(of.percent).arg(study, percent, body);
  }
  return counts ? sentence(of.round).arg(study, body, QString::number(round)) : sentence(of.line).arg(study, body);
}

} // namespace

QString aboutCount(double count) { return QLocale().toString(rounded(count), 'f', 0); }

QString meshingText(const QString& study, double elements, const QJsonObject& progress) {
  if (!(elements > kLargeMesh)) {
    return meshingLine(kMeshing, study, progress);
  }
  // Qt's plural forms take an int; a count cut there is "more than" that. No
  // mesh ends below it: the mesher takes 5 million elements at most and refuses
  // a body whose surface alone is divided this finely.
  constexpr double kMost = 2.0e9;
  const int count = static_cast<int>(std::min(rounded(elements), kMost));
  return meshingLine(elements > kMost ? kMeshingMoreThan : kMeshingAbout, study, progress, count);
}

QString solveMeshingText(const QString& study, const QJsonObject& progress) {
  return meshingLine(kSolving, study, progress);
}

} // namespace mitcad::simulate
