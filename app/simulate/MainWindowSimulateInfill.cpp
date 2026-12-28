// SPDX-License-Identifier: MIT
// Optimize Infill of the Simulate workspace's Print Strength tab
// (mitcad#6068, app/COMMANDS.md "The Simulate workspace: Optimize Infill";
// core/model-api/src/reference/simulation.md "Optimized infill"):
//
// - Optimize Infill: the study's `infill` part (its target: the stiffest
//   print of a mean infill, or the lightest that holds a safety factor and a
//   displacement (mitcad#6645), the levels, the lowest and highest infill, the smallest member and the
//   wall loops tried), each field showing the value it takes when empty; its
//   OK runs edit_simulation_study, with the check off it takes the part away.
// - A solve's wall loop counts and iterations in the status line, and its
//   end in the log and the message band.
// - Use in Print Settings for a study with an optimized infill: the model's
//   use_simulation_infill (one undo step).
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "InfillResults.hpp"
#include "LightestInputs.hpp"
#include "LightestResults.hpp"
#include "SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <exception>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

// The model's defaults (core/fea/src/topology/infill.rs: DEFAULT_LEVELS,
// DEFAULT_FLOOR, DEFAULT_CAP and DEFAULT_ITERATIONS), shown in the empty
// fields.
const QString kDefaultLevels = QStringLiteral("3");
const QString kDefaultFloor = QStringLiteral("10");
const QString kDefaultCap = QStringLiteral("70");
const QString kDefaultIterations = QStringLiteral("100");

QString infillNumber(double value) { return QString::number(value, 'g', 12); }

bool typedNumber(const CommandState& state, const QString& id) {
  return !state.text(id).trimmed().isEmpty() && std::isfinite(state.value(id));
}

// A print value the study solves with (`simulation_print`), NaN for none.
double printValue(const CommandState& state, const QString& id) {
  return state.object(QStringLiteral("print"))
      .value(QStringLiteral("values"))
      .toObject()
      .value(id)
      .toObject()
      .value(QStringLiteral("value"))
      .toDouble(std::nan(""));
}

// The auto text of a number that may be missing.
QString shownNumber(double value) { return std::isfinite(value) ? infillNumber(value) : QString(); }

// Target's other choice (mitcad#6645), its label given in English to the
// panel, which translates it in the "Choice" context. The row's id is not
// the part's key `target`: that is the id of Mean Infill, the stiffest
// print's target.
[[maybe_unused]] const char* const kInfillTargets[] = {QT_TRANSLATE_NOOP("Choice", "Stiffest")};
const QString kTargetRow = QStringLiteral("goal");
const QString kStiffest = QStringLiteral("stiffest");

bool wantsLightest(const CommandState& state) { return state.choice(kTargetRow) == simulate::lightestTarget(); }

// The fields with their keys in the study's `infill` part.
struct InfillField {
  const char* id;
  bool length;
  bool count;
};
const InfillField kInfillFields[] = {{"target", false, false},      {"levels", false, true},
                                     {"floor", false, false},       {"cap", false, false},
                                     {"member_size", true, false},  {"voxel_size", true, false},
                                     {"max_iterations", false, true}};

} // namespace

CommandDef MainWindow::simulationInfillCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.optimize_infill");
  def.name = tr("Optimize Infill");
  def.icon = QStringLiteral("infill-zones");
  def.tooltip = tr("Finds the wall loops and infill zones of the stiffest or lightest print");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("infill"),       QStringLiteral("optimization"),
                  QStringLiteral("density"),    QStringLiteral("wall loops"),   QStringLiteral("zones"),
                  QStringLiteral("modifier"),   QStringLiteral("3d print"),
                  QStringLiteral("lightest")};
  const auto on = [](const CommandState& state) { return state.checked(QStringLiteral("optimize")); };
  const auto stiffest = [](const CommandState& state) {
    return state.checked(QStringLiteral("optimize")) && !wantsLightest(state);
  };
  const auto lightest = [](const CommandState& state) {
    return state.checked(QStringLiteral("optimize")) && wantsLightest(state);
  };
  const auto fixed = [](const QString& text) {
    return [text](const CommandState&, const CommandContext&) { return text; };
  };
  def.inputs = {
      checkInput(QStringLiteral("optimize"), tr("Optimize When Solving"), true)
          .withTooltip(tr("Solve looks for the infill; off: it analyzes the print as set")),
      choiceInput(kTargetRow, tr("Target"),
                  {{kStiffest, QStringLiteral("Stiffest")}, simulate::lightestChoice()}, kStiffest)
          .withVisible(on)
          .withTooltip(tr("The stiffest print of a mass, or the lightest that carries the loads")),
      valueInput(QStringLiteral("target"), tr("Mean Infill (%)"), ValueKind::Unitless, QString())
          .withAutoFromModel([](const CommandState& state, const CommandContext&) {
            return shownNumber(printValue(state, QStringLiteral("infill_density")));
          })
          .withVisible(stiffest)
          .withTooltip(tr("With the study's wall loops it sets the mass; empty: the study's infill")),
  };
  // Lightest's two rows stand where Mean Infill does (mitcad#6645).
  def.inputs << simulate::lightestInputs(lightest);
  def.inputs << QVector<InputDef>{
      valueInput(QStringLiteral("levels"), tr("Levels"), ValueKind::Unitless, QString())
          .withAuto(fixed(kDefaultLevels))
          .withVisible(on)
          .withTooltip(tr("How many infill densities are printed, 2 to 5; empty: 3")),
      valueInput(QStringLiteral("floor"), tr("Lowest Infill (%)"), ValueKind::Unitless, QString())
          .withAuto(fixed(kDefaultFloor))
          .withVisible(on)
          .withTooltip(tr("No zone is printed below it; empty: 10")),
      valueInput(QStringLiteral("cap"), tr("Highest Infill (%)"), ValueKind::Unitless, QString())
          .withAuto(fixed(kDefaultCap))
          .withVisible(on)
          .withTooltip(tr("No zone is printed above it; empty: 70")),
      valueInput(QStringLiteral("member_size"), tr("Smallest Member"), ValueKind::Length, QString())
          .withAutoFromModel([](const CommandState& state, const CommandContext&) {
            const QString text = shownNumber(2.0 * printValue(state, QStringLiteral("line_width")));
            return text.isEmpty() ? text : simulate::withUnit(text, QStringLiteral("mm"));
          })
          .withVisible(on)
          .withTooltip(tr("Zones thinner than this are not made; empty: twice the line width")),
      valueInput(QStringLiteral("wall_loops_from"), tr("Wall Loops From"), ValueKind::Unitless, QString())
          .withAutoFromModel([](const CommandState& state, const CommandContext&) {
            return shownNumber(printValue(state, QStringLiteral("wall_loops")));
          })
          .withHeading(tr("Walls"))
          .withVisible(on)
          .withTooltip(tr("The fewest wall loops tried; empty: the study's own count")),
      valueInput(QStringLiteral("wall_loops_to"), tr("Wall Loops To"), ValueKind::Unitless, QString())
          .withAutoFromModel([](const CommandState& state, const CommandContext&) {
            return shownNumber(2.0 * printValue(state, QStringLiteral("wall_loops")));
          })
          .withVisible(on)
          .withTooltip(tr("The most wall loops tried, as many as From keeps them; empty: twice the study's")),
      valueInput(QStringLiteral("voxel_size"), tr("Voxel Size"), ValueKind::Length, QString())
          .withAuto(fixed(QStringLiteral("auto")))
          .withHeading(tr("Optimization"))
          .withVisible(on)
          .withTooltip(tr("The side of the optimization's voxels; empty: about 60 000 in the body's box")),
      valueInput(QStringLiteral("max_iterations"), tr("Iterations"), ValueKind::Unitless, QString())
          .withAuto(fixed(kDefaultIterations))
          .withVisible(on)
          .withTooltip(tr("The most design iterations for each wall loop count; empty: 100")),
  };
  def.init = [this](CommandState& state, const CommandContext&) {
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    const QString name = str(study, "name");
    state.setObject(QStringLiteral("study"), study);
    QJsonObject print;
    try {
      print = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_print")},
                           {QStringLiteral("study"), name}});
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation print values not read: %1").arg(logname::text(errorText(e)));
    }
    state.setObject(QStringLiteral("print"), print);
    const QJsonObject infill = study.value(QStringLiteral("infill")).toObject();
    if (simulate::isLightest(infill)) {
      state.setChoice(kTargetRow, simulate::lightestTarget());
      simulate::readLightest(state, infill);
    }
    for (const InfillField& field : kInfillFields) {
      const QString id = QString::fromLatin1(field.id);
      if (infill.value(id).isDouble()) {
        state.setText(id, infillNumber(infill.value(id).toDouble()) + (field.length ? QStringLiteral(" mm") : QString()));
      }
    }
    const QJsonArray loops = infill.value(QStringLiteral("wall_loops")).toArray();
    if (loops.size() == 2) {
      state.setText(QStringLiteral("wall_loops_from"), infillNumber(loops.at(0).toDouble()));
      state.setText(QStringLiteral("wall_loops_to"), infillNumber(loops.at(1).toDouble()));
    }
    // "Simulation infill panel: PrintStrength1: off, infill 20 %, wall loops
    // 2, line width 0.45": what the empty fields take.
    qInfo().noquote() << QStringLiteral("Simulation infill panel: %1: %2, infill %3 %, wall loops %4, line width %5")
                             .arg(name,
                                  study.value(QStringLiteral("infill")).isObject() ? QStringLiteral("on")
                                                                                   : QStringLiteral("off"),
                                  shownNumber(printValue(state, QStringLiteral("infill_density"))),
                                  shownNumber(printValue(state, QStringLiteral("wall_loops"))),
                                  shownNumber(printValue(state, QStringLiteral("line_width"))));
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (!state.checked(QStringLiteral("optimize"))) {
      return Built::of(QJsonObject());
    }
    // What no print could take; the rest the model checks, in words.
    for (const char* key : {"levels", "wall_loops_from", "wall_loops_to", "max_iterations"}) {
      const QString id = QString::fromLatin1(key);
      if (typedNumber(state, id) && (state.value(id) < 0.0 || state.value(id) != std::floor(state.value(id)))) {
        return Built::failure(tr("A count is a whole number."), id);
      }
    }
    if (wantsLightest(state)) {
      return simulate::checkLightest(state);
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QString name = str(state.object(QStringLiteral("study")), "name");
    QJsonValue infill = false;
    if (state.checked(QStringLiteral("optimize"))) {
      QJsonObject settings;
      for (const InfillField& field : kInfillFields) {
        const QString id = QString::fromLatin1(field.id);
        if (!typedNumber(state, id) || (id == QStringLiteral("target") && wantsLightest(state))) {
          continue;
        }
        if (field.count) {
          settings.insert(id, static_cast<qint64>(std::llround(state.value(id))));
        } else {
          settings.insert(id, state.value(id));
        }
      }
      if (wantsLightest(state)) {
        simulate::writeLightest(state, settings);
      }
      // Both ends together: the one left empty takes the value it shows, but
      // never past the one typed.
      const QString fromId = QStringLiteral("wall_loops_from");
      const QString toId = QStringLiteral("wall_loops_to");
      const bool fromTyped = typedNumber(state, fromId);
      const bool toTyped = typedNumber(state, toId);
      if (fromTyped || toTyped) {
        const double own = printValue(state, QStringLiteral("wall_loops"));
        const double from = fromTyped ? state.value(fromId) : std::isfinite(own) ? own : 0.0;
        const double to = toTyped ? state.value(toId) : std::isfinite(own) ? 2.0 * own : from;
        settings.insert(QStringLiteral("wall_loops"),
                        QJsonArray{static_cast<qint64>(std::llround(fromTyped ? from : std::min(from, to))),
                                   static_cast<qint64>(std::llround(toTyped ? to : std::max(from, to)))});
      }
      infill = settings;
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                              {QStringLiteral("name"), name},
                              {QStringLiteral("infill"), infill}};
    if (!runModelCommand(command)) {
      qInfo().noquote() << QStringLiteral("Simulation infill settings refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Simulation infill settings of %1: %2")
                             .arg(name, infill.isObject() ? QString::fromUtf8(compactJson(infill.toObject()))
                                                          : QStringLiteral("off"));
    return true;
  };
  return def;
}

bool MainWindow::reportInfillSolve(const QString& study, const QJsonObject& result) {
  const QJsonObject optimised =
      result.value(QStringLiteral("printed")).toObject().value(QStringLiteral("optimised")).toObject();
  if (optimised.isEmpty()) {
    return false;
  }
  qInfo().noquote() << simulate::infillLog(study, optimised);
  // The lightest print (mitcad#6645): how the search ended and its numbers.
  const QJsonObject lightest = optimised.value(QStringLiteral("lightest")).toObject();
  if (!lightest.isEmpty()) {
    reportLightest(study, lightest, optimised.value(QStringLiteral("mean_density")).toDouble() / 100.0);
    return true;
  }
  const double gain = 100.0 * optimised.value(QStringLiteral("stiffness_gain")).toDouble();
  const int loops = optimised.value(QStringLiteral("wall_loops")).toInt();
  const QString percent = simulate::withUnit(QString::number(std::abs(gain), 'f', 1), QStringLiteral("%"));
  const QString found =
      (gain >= 0.0
           //: %1 the study, %2 how much stiffer, with its percent sign ("18.0 %").
           ? tr("%1: with %n wall loop(s) the infill zones are %2 stiffer than uniform infill of the same mass.",
                nullptr, loops)
           //: %1 the study, %2 how much less stiff, with its percent sign ("18.0 %").
           : tr("%1: with %n wall loop(s) the infill zones are %2 less stiff than uniform infill of the same mass.",
                nullptr, loops))
          .arg(study, percent);
  if (optimised.value(QStringLiteral("stopped")).toBool()) {
    showStatus(found + QLatin1Char(' ') + tr("The search was stopped before its last wall loop count."),
               NoticeLevel::Information);
    return true;
  }
  if (!optimised.value(QStringLiteral("lower_safety")).toArray().isEmpty()) {
    showStatus(found + QLatin1Char(' ') + tr("A safety factor is lower than with the uniform infill: see Results."),
               NoticeLevel::Warning);
    return true;
  }
  showStatus(found + QLatin1Char(' ') + tr("Results shows the zones."), NoticeLevel::Success);
  return true;
}

void MainWindow::reportLightest(const QString& study, const QJsonObject& lightest, double share,
                                const QStringList& warnings) {
  qInfo().noquote() << simulate::lightestLog(study, lightest);
  const simulate::Say say = [](const QString& text) { return modelMessage(text); };
  QString said = simulate::lightestSummary(study, lightest, share, simulate::unitsFor(lengthUnit()), say);
  for (const QString& line : warnings) {
    said += QLatin1Char(' ') + line;
  }
  // Never a success when it does not hold, was stopped or ran out of rounds;
  // a thin member's place is painted while the pointer is over the message.
  showPlacedStatus(said,
                   simulate::lightestWarns(lightest) || !warnings.isEmpty() ? NoticeLevel::Warning
                   : simulate::lightestSucceeded(lightest)                  ? NoticeLevel::Success
                                                                            : NoticeLevel::Information,
                   simulate::bucklingPlaces(lightest));
}

bool MainWindow::useSimulationInfill(const QJsonObject& study) {
  if (!study.value(QStringLiteral("infill")).isObject()) {
    return false;
  }
  const QString name = str(study, "name");
  QJsonObject used;
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("use_simulation_infill")},
                            {QStringLiteral("name"), name}};
  if (!runModelCommand(command, &used)) {
    qInfo().noquote() << QStringLiteral("Simulation infill use refused: %1").arg(logname::text(m_lastError));
    return true;
  }
  const int zones = static_cast<int>(used.value(QStringLiteral("zones")).toArray().size());
  const int loops = used.value(QStringLiteral("wall_loops")).toInt();
  const QString feature = str(used, "feature_name");
  qInfo().noquote() << QStringLiteral("Simulation infill used: %1: %2 on %3, %4 zones, %5 wall loops")
                           .arg(name, feature, str(used, "body"))
                           .arg(zones)
                           .arg(loops);
  showStatus(tr("%1 and %n wall loop(s) are now in the body's print settings.", nullptr, loops).arg(feature),
             NoticeLevel::Success);
  return true;
}

} // namespace mitcad
