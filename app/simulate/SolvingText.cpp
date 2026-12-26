// SPDX-License-Identifier: MIT
// The status line of a running solve after its meshing: see SolvingText.hpp.
#include "SolvingText.hpp"

#include <QCoreApplication>

namespace mitcad::simulate {

namespace {

// The stage's sentence, with places for the study and the percent.
QString stageSentence(const QString& stage) {
  if (stage == QStringLiteral("check")) {
    //: %1 the study, %2 the percent of this stage done.
    return QCoreApplication::translate("SimulationSolve", "Solving %1: checking %2%");
  }
  if (stage == QStringLiteral("assembly")) {
    //: %1 the study, %2 the percent of this stage done.
    return QCoreApplication::translate("SimulationSolve", "Solving %1: assembling %2%");
  }
  if (stage == QStringLiteral("factorisation")) {
    //: %1 the study, %2 the percent of this stage done.
    return QCoreApplication::translate("SimulationSolve", "Solving %1: factorizing %2%");
  }
  if (stage == QStringLiteral("solve")) {
    //: %1 the study, %2 the percent of this stage done.
    return QCoreApplication::translate("SimulationSolve", "Solving %1: solving %2%");
  }
  // A topology study's design iterations (mitcad#3281).
  if (stage == QStringLiteral("optimise")) {
    //: %1 the study, %2 the percent of this stage done.
    return QCoreApplication::translate("SimulationSolve", "Solving %1: optimizing %2%");
  }
  // A fatigue study's own part, after its static study's (mitcad#6150).
  if (stage == QStringLiteral("fatigue")) {
    //: %1 the study, %2 the percent of this stage done.
    return QCoreApplication::translate("SimulationSolve", "Solving %1: counting the damage %2%");
  }
  //: %1 the study, %2 the percent of this stage done.
  return QCoreApplication::translate("SimulationSolve", "Solving %1: computing the stresses %2%");
}

} // namespace

QString stageSolvingText(const QString& study, const QString& stage, int percent) {
  return stageSentence(stage).arg(study, QString::number(percent));
}

QString topologySolvingText(const QString& study, int iteration, const QString& compliance, const QString& volume) {
  //: %1 the study, %3 the compliance with its unit ("1230 N·mm"), %4 the volume with its percent sign ("35.2 %").
  return QCoreApplication::translate("SimulationSolve", "Solving %1: iteration %2, compliance %3, volume %4")
      .arg(study, QString::number(iteration), compliance, volume);
}

QString timeSolvingText(const QString& study, const QString& reached, const QString& end) {
  //: %1 the study, %2 the time reached and %3 the study's end, both with their unit ("12.5 min").
  return QCoreApplication::translate("SimulationSolve", "Solving %1: %2 of %3").arg(study, reached, end);
}

} // namespace mitcad::simulate
