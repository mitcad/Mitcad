// SPDX-License-Identifier: MIT
// Nonlinear studies in the Simulate workspace (mitcad#3279; app/COMMANDS.md "The
// Simulate workspace"; core/model-api/src/reference/simulation.md "Nonlinear simulation
// studies"):
//
// - Nonlinear Settings: large displacements, the load steps, the iterations
//   a step may take and how often it may be halved, the load case; its OK
//   runs edit_simulation_study with the study's `nonlinear` part.
// - Plasticity: the bodies that yield and how they harden (by default
//   along their material's stress–strain curve, mitcad#3354; bilinear: the
//   yield strength, the material's unless typed, and the tangent modulus;
//   or a stress–strain curve of the study's), or Elastic to take them out;
//   its OK puts them into the `nonlinear` part's `plastic` list. A plastic
//   body's Browser row opens it on that body (mitcad#3354).
// - Convergence: the residual per iteration of every load increment the
//   solve tried, and why a study stopped short of its full load; during the
//   solve, the increments that have ended and the running step (mitcad#7002).
// - Load–Displacement: the displacement at a point at every load step
//   (the simulation_results query's probe curve), drawn as a chart over
//   its lines (mitcad#3354, framework/NoteChart.hpp).
// - A solve's steps in the log and, when it stopped short of the full
//   load, the reason in the message band; Results' Animate Steps: the load
//   steps shown one after another (simulate/NonlinearSteps.hpp).
// - While a study is solved (mitcad#6969): the load steps kept so far in the
//   view and in an open Results panel, the last one unless another was chosen
//   (app/command-notes/simulation-steps-so-far.md).
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "ExperimentalNotice.hpp"
#include "NonlinearSteps.hpp"
#include "PathCurve.hpp"
#include "SimulationResults.hpp"
#include "KeptInUnit.hpp"
#include "SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QPointer>
#include <QRegularExpression>
#include <QTimer>
#include <QtLogging>

namespace mitcad {
namespace {

// The choices' labels, given in English to the panels, which translate
// them in the "Choice" context.
[[maybe_unused]] const char* const kNonlinearChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Bilinear"), QT_TRANSLATE_NOOP("Choice", "Stress–strain curve"),
    QT_TRANSLATE_NOOP("Choice", "Elastic"), QT_TRANSLATE_NOOP("Choice", "Every load"),
    // mitcad#3354: the plastic body's law from its material.
    QT_TRANSLATE_NOOP("Choice", "From material")};

// The load case choice's key for none named: the study's first, or every
// load when it has no load cases.
const QString kFirstCase = QStringLiteral("first");

QString nonlinearNumber(double value) { return QString::number(value, 'g', 12); }

bool isNonlinear(const QJsonObject& study) { return str(study, "kind") == QStringLiteral("nonlinear"); }

// The names of a study's plastic bodies without a law (mitcad#3354): the
// rows of the simulation_studies query's `plastic_bodies` whose law is
// none (neither the study nor the material gives one).
QStringList plasticWithoutLaw(const QJsonObject& study) {
  QStringList names;
  for (const QJsonValue& value : study.value(QStringLiteral("plastic_bodies")).toArray()) {
    const QJsonObject row = value.toObject();
    if (str(row, "law") == QStringLiteral("none")) {
      names << str(row, "name");
    }
  }
  return names;
}

// A value input's text typed and a finite number.
bool typedNumber(const CommandState& state, const QString& id) {
  return !state.text(id).trimmed().isEmpty() && std::isfinite(state.value(id));
}

// "0.00125 250; 0.01 270": strain and stress pairs, the stresses in the
// shown unit; empty when the text is not such pairs.
QJsonArray parseCurve(const QString& text, const simulate::QuantityUnit& stress) {
  QJsonArray points;
  const QStringList pairs = text.split(QLatin1Char(';'), Qt::SkipEmptyParts);
  for (const QString& pair : pairs) {
    const QStringList values = pair.trimmed().split(QRegularExpression(QStringLiteral("[\\s,]+")), Qt::SkipEmptyParts);
    if (values.size() != 2) {
      return QJsonArray();
    }
    bool strainOk = false;
    bool stressOk = false;
    const double strain = values.at(0).toDouble(&strainOk);
    const double shown = values.at(1).toDouble(&stressOk);
    if (!strainOk || !stressOk || !std::isfinite(strain) || !std::isfinite(shown)) {
      return QJsonArray();
    }
    points.append(QJsonArray{strain, simulate::toModel(shown, stress)});
  }
  return points;
}

} // namespace

void MainWindow::registerSimulateNonlinearCommands() {
  m_registry->add(simulationNonlinearCommand());
  m_registry->add(simulationPlasticityCommand());
  m_registry->add(simulationConvergenceCommand());
  m_registry->add(simulationCurveCommand());
}

// ---------------------------------------------------------------------------
// Nonlinear Settings

CommandDef MainWindow::simulationNonlinearCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.nonlinear_settings");
  def.name = tr("Nonlinear Settings");
  def.icon = QStringLiteral("settings");
  def.tooltip = tr("Sets the load steps and the displacements of the current nonlinear study");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("nonlinear"), QStringLiteral("large displacement"),
                  QStringLiteral("load step"), QStringLiteral("newton"), QStringLiteral("increment")};
  def.inputs = {
      checkInput(QStringLiteral("large_displacements"), tr("Large Displacements"), true)
          .withTooltip(tr("Follows large displacements and rotations; pressures turn with their faces")),
      valueInput(QStringLiteral("steps"), tr("Load Steps"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("10"); })
          .withTooltip(tr("Equal steps from no load to the full load")),
      valueInput(QStringLiteral("max_iterations"), tr("Iterations per Step"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("25"); })
          .withTooltip(tr("Iterations a step may take before it is halved")),
      valueInput(QStringLiteral("max_bisections"), tr("Halvings"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("8"); })
          .withTooltip(tr("How many times a step that does not converge may be halved")),
      choiceInput(QStringLiteral("load_case"), tr("Load Case"), {}, kFirstCase)
          .withChoices([](const CommandState& state) {
            const QJsonArray cases = state.object(QStringLiteral("study")).value(QStringLiteral("load_cases")).toArray();
            QVector<QPair<QString, QString>> choices;
            if (cases.isEmpty()) {
              choices.append(qMakePair(kFirstCase, QStringLiteral("Every load")));
            }
            for (const QJsonValue& value : cases) {
              const QString name = str(value.toObject(), "name");
              choices.append(qMakePair(name, name));
            }
            return choices;
          })
          .withTooltip(tr("The loads the steps apply")),
  };
  def.enabled = [this] { return isNonlinear(m_snapshot.simulationStudy(simulationStudy())); };
  def.init = [this](CommandState& state, const CommandContext&) {
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    state.setObject(QStringLiteral("study"), study);
    const QJsonObject nonlinear = study.value(QStringLiteral("nonlinear")).toObject();
    state.setChecked(QStringLiteral("large_displacements"),
                     nonlinear.value(QStringLiteral("large_displacements")).toBool(true));
    for (const char* key : {"steps", "max_iterations", "max_bisections"}) {
      const QString id = QString::fromLatin1(key);
      if (nonlinear.contains(id)) {
        state.setText(id, nonlinearNumber(nonlinear.value(id).toDouble()));
      }
    }
    QString chosen = str(nonlinear, "load_case");
    const QJsonArray cases = study.value(QStringLiteral("load_cases")).toArray();
    if (chosen.isEmpty()) {
      chosen = cases.isEmpty() ? kFirstCase : str(cases.first().toObject(), "name");
    }
    state.setChoice(QStringLiteral("load_case"), chosen);
    qInfo().noquote() << QStringLiteral("Simulation nonlinear settings panel: %1").arg(str(study, "name"));
  };
  def.build = [](const CommandState&, const CommandContext&) -> Built { return Built::of(QJsonObject()); };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QJsonObject study = state.object(QStringLiteral("study"));
    const QString name = str(study, "name");
    // The plastic bodies and the tolerance stay as they are.
    QJsonObject nonlinear = study.value(QStringLiteral("nonlinear")).toObject();
    if (state.checked(QStringLiteral("large_displacements"))) {
      nonlinear.remove(QStringLiteral("large_displacements"));
    } else {
      nonlinear.insert(QStringLiteral("large_displacements"), false);
    }
    for (const char* key : {"steps", "max_iterations", "max_bisections"}) {
      const QString id = QString::fromLatin1(key);
      if (typedNumber(state, id)) {
        nonlinear.insert(id, static_cast<qint64>(std::llround(state.value(id))));
      } else {
        nonlinear.remove(id);
      }
    }
    const QString loadCase = state.choice(QStringLiteral("load_case"));
    if (loadCase.isEmpty() || loadCase == kFirstCase) {
      nonlinear.remove(QStringLiteral("load_case"));
    } else {
      nonlinear.insert(QStringLiteral("load_case"), loadCase);
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                              {QStringLiteral("name"), name},
                              {QStringLiteral("nonlinear"), nonlinear}};
    if (!runModelCommand(command)) {
      qInfo().noquote() << QStringLiteral("Simulation nonlinear settings refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    qInfo().noquote()
        << QStringLiteral("Simulation nonlinear settings of %1: %2").arg(name, QString::fromUtf8(compactJson(nonlinear)));
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Plasticity

CommandDef MainWindow::simulationPlasticityCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.plasticity");
  def.name = tr("Plasticity");
  def.icon = QStringLiteral("material");
  def.tooltip = tr("Sets which bodies of the current nonlinear study yield and how they harden");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("nonlinear"), QStringLiteral("plastic"),
                  QStringLiteral("yield"), QStringLiteral("hardening"), QStringLiteral("stress strain"),
                  QStringLiteral("von mises")};
  const auto bilinear = [](const CommandState& state) {
    return state.choice(QStringLiteral("hardening")) == QStringLiteral("bilinear");
  };
  const auto curve = [](const CommandState& state) {
    return state.choice(QStringLiteral("hardening")) == QStringLiteral("curve");
  };
  // A label with the design's stress unit (MPa, or psi in an inch design).
  const auto stressLabel = [this](const QString& text) {
    return [this, text](const CommandState&) {
      return tr("%1 (%2)").arg(text, simulate::unitsFor(lengthUnit()).stress.name);
    };
  };
  const KeptText keptStress =
      simulate::keptIn([this] { return simulate::unitsFor(lengthUnit()); }, &simulate::Units::stress);
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), tr("Bodies"), SelectKind::Body, 0, 0)
          .withTooltip(tr("The bodies that yield; none: every body of the study")),
      // By default along the material's stress–strain curve (mitcad#3354).
      choiceInput(QStringLiteral("hardening"), tr("Hardening"),
                  {{QStringLiteral("material"), QStringLiteral("From material")},
                   {QStringLiteral("bilinear"), QStringLiteral("Bilinear")},
                   {QStringLiteral("curve"), QStringLiteral("Stress–strain curve")},
                   {QStringLiteral("elastic"), QStringLiteral("Elastic")}},
                  QStringLiteral("material"))
          .withTooltip(tr("How the material hardens once it yields; Elastic: it does not yield")),
      valueInput(QStringLiteral("yield_strength"), tr("Yield Strength (MPa)"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Material's"); })
          .withLabel(stressLabel(tr("Yield Strength")))
          .withKept(keptStress)
          .withVisible(bilinear)
          .withTooltip(tr("Empty: the material's yield strength")),
      valueInput(QStringLiteral("tangent_modulus"), tr("Tangent Modulus (MPa)"), ValueKind::Unitless, QString())
          .withLabel(stressLabel(tr("Tangent Modulus")))
          .withKept(keptStress)
          .withVisible(bilinear)
          .withTooltip(tr("The slope of the stress–strain line past yield; 0: perfectly plastic")),
      textInput(QStringLiteral("curve"), tr("Curve"))
          .withVisible(curve)
          .withTooltip(tr("Strain and true stress pairs from the yield point on, separated by semicolons")),
      noteInput(QStringLiteral("plastic"),
                [](const CommandState& state) {
                  InputNote note;
                  const QJsonObject study = state.object(QStringLiteral("study"));
                  const QJsonArray plastic =
                      study.value(QStringLiteral("nonlinear")).toObject().value(QStringLiteral("plastic")).toArray();
                  const QJsonArray uids = study.value(QStringLiteral("bodies")).toArray();
                  const QJsonArray names = study.value(QStringLiteral("body_names")).toArray();
                  QStringList yielding;
                  for (const QJsonValue& value : plastic) {
                    const QString uid = str(value.toObject(), "body");
                    QString shown = uid;
                    for (qsizetype i = 0; i < uids.size() && i < names.size(); ++i) {
                      if (str(uids.at(i).toObject(), "body") == uid) {
                        shown = names.at(i).toString();
                      }
                    }
                    yielding << shown;
                  }
                  note.text = yielding.isEmpty() ? tr("No body of the study yields yet.")
                                                 : tr("Yielding now: %1").arg(yielding.join(QStringLiteral(", ")));
                  // A plastic body without a law (mitcad#3354): a warning.
                  const qsizetype lawless = plasticWithoutLaw(study).size();
                  if (lawless > 0) {
                    note.notice = tr("%n plastic body(s) without a law: give the material a stress–strain curve, or "
                                     "choose Bilinear or Stress–strain curve.",
                                     nullptr, static_cast<int>(lawless));
                    note.noticeLevel = NoticeLevel::Warning;
                  }
                  return note;
                },
                nullptr),
  };
  def.enabled = [this] { return isNonlinear(m_snapshot.simulationStudy(simulationStudy())); };
  // A plastic body's Browser row (mitcad#3354): the panel on that body with
  // its law.
  def.load = [this](const QJsonObject& entry, CommandState& state, const CommandContext&) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    Selection body;
    body.append(SelectionItem{SelectKind::Body, str(entry, "body"), QString(), QString()});
    state.setItems(QStringLiteral("bodies"), body);
    const QJsonArray points = entry.value(QStringLiteral("curve")).toArray();
    if (entry.contains(QStringLiteral("tangent_modulus"))) {
      state.setChoice(QStringLiteral("hardening"), QStringLiteral("bilinear"));
      state.setText(QStringLiteral("tangent_modulus"),
                    nonlinearNumber(simulate::toShown(entry.value(QStringLiteral("tangent_modulus")).toDouble(), units.stress)));
      if (entry.contains(QStringLiteral("yield_strength"))) {
        state.setText(QStringLiteral("yield_strength"),
                      nonlinearNumber(simulate::toShown(entry.value(QStringLiteral("yield_strength")).toDouble(), units.stress)));
      }
    } else if (!points.isEmpty()) {
      state.setChoice(QStringLiteral("hardening"), QStringLiteral("curve"));
      QStringList pairs;
      for (const QJsonValue& value : points) {
        const QJsonArray point = value.toArray();
        pairs << QStringLiteral("%1 %2").arg(nonlinearNumber(point.at(0).toDouble()),
                                             nonlinearNumber(simulate::toShown(point.at(1).toDouble(), units.stress)));
      }
      state.setText(QStringLiteral("curve"), pairs.join(QStringLiteral("; ")));
    } else {
      state.setChoice(QStringLiteral("hardening"), QStringLiteral("material"));
    }
  };
  def.init = [this](CommandState& state, const CommandContext&) {
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    state.setObject(QStringLiteral("study"), study);
    qInfo().noquote() << QStringLiteral("Simulation plasticity panel: %1").arg(str(study, "name"));
  };
  def.build = [this, bilinear, curve](const CommandState& state, const CommandContext&) -> Built {
    if (!isNonlinear(m_snapshot.simulationStudy(simulationStudy()))) {
      return Built::failure(tr("Plasticity belongs to a nonlinear study: add one with New Study."));
    }
    if (bilinear(state) && !typedNumber(state, QStringLiteral("tangent_modulus"))) {
      return Built::failure(tr("Type the tangent modulus: the slope of the stress–strain line past yield."),
                            QStringLiteral("tangent_modulus"));
    }
    if (curve(state) &&
        parseCurve(state.text(QStringLiteral("curve")), simulate::unitsFor(lengthUnit()).stress).isEmpty()) {
      return Built::failure(tr("Type the curve as strain and stress pairs separated by semicolons."),
                            QStringLiteral("curve"));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QJsonObject study = state.object(QStringLiteral("study"));
    const QString name = str(study, "name");
    const QString hardening = state.choice(QStringLiteral("hardening"));
    QStringList bodies;
    for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
      if (!bodies.contains(item.owner)) {
        bodies << item.owner;
      }
    }
    if (bodies.isEmpty()) {
      for (const QJsonValue& body : study.value(QStringLiteral("bodies")).toArray()) {
        bodies << str(body.toObject(), "body");
      }
    }
    QJsonObject nonlinear = study.value(QStringLiteral("nonlinear")).toObject();
    // The chosen bodies' entries replaced; the others kept.
    QJsonArray plastic;
    for (const QJsonValue& value : nonlinear.value(QStringLiteral("plastic")).toArray()) {
      if (!bodies.contains(str(value.toObject(), "body"))) {
        plastic.append(value);
      }
    }
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    if (hardening != QStringLiteral("elastic")) {
      for (const QString& body : std::as_const(bodies)) {
        // From material (mitcad#3354): the body alone, its law its
        // material's stress–strain curve.
        QJsonObject entry{{QStringLiteral("body"), body}};
        if (hardening == QStringLiteral("curve")) {
          entry.insert(QStringLiteral("curve"), parseCurve(state.text(QStringLiteral("curve")), units.stress));
        } else if (hardening == QStringLiteral("bilinear")) {
          entry.insert(QStringLiteral("tangent_modulus"),
                       simulate::toModel(state.value(QStringLiteral("tangent_modulus")), units.stress));
          if (typedNumber(state, QStringLiteral("yield_strength"))) {
            entry.insert(QStringLiteral("yield_strength"),
                         simulate::toModel(state.value(QStringLiteral("yield_strength")), units.stress));
          }
        }
        plastic.append(entry);
      }
    }
    if (plastic.isEmpty()) {
      nonlinear.remove(QStringLiteral("plastic"));
    } else {
      nonlinear.insert(QStringLiteral("plastic"), plastic);
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                              {QStringLiteral("name"), name},
                              {QStringLiteral("nonlinear"), nonlinear}};
    if (!runModelCommand(command)) {
      qInfo().noquote() << QStringLiteral("Simulation plasticity refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Simulation plasticity of %1: %2 for %3")
                             .arg(name, hardening, bodies.join(QStringLiteral(", ")));
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Convergence

CommandDef MainWindow::simulationConvergenceCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.convergence");
  def.name = tr("Convergence");
  def.icon = QStringLiteral("version-history");
  def.tooltip = tr("Lists each load step's residuals, iteration by iteration");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("nonlinear"), QStringLiteral("convergence"),
                  QStringLiteral("residual"), QStringLiteral("iterations"), QStringLiteral("history")};
  // The running solve's increments (mitcad#7002), else the results'.
  const auto nonlinearOf = [](const CommandState& state) {
    const QJsonObject live = state.object(QStringLiteral("live"));
    return live.isEmpty() ? state.object(QStringLiteral("results")).value(QStringLiteral("nonlinear")).toObject() : live;
  };
  def.inputs = {
      // The step being solved, as the status line has it (mitcad#7002).
      noteInput(QStringLiteral("running"),
                [](const CommandState& state) {
                  InputNote note;
                  note.text = str(state.object(QStringLiteral("live")), "running");
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("stopped"),
                [nonlinearOf](const CommandState& state) {
                  InputNote note;
                  const QString stopped = str(nonlinearOf(state), "stopped");
                  if (!stopped.isEmpty()) {
                    note.text = MainWindow::tr("Stopped short of the full load: %1").arg(stopped);
                  }
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("history"),
                [nonlinearOf](const CommandState& state) {
                  InputNote note;
                  const QJsonObject live = state.object(QStringLiteral("live"));
                  const QStringList lines = simulate::convergenceLines(nonlinearOf(state));
                  if (!lines.isEmpty()) {
                    note.text = lines.join(QLatin1Char('\n'));
                    // The log has only what is new of a list that grows.
                    const qsizetype fresh = live.value(QStringLiteral("fresh")).toInt();
                    note.log = lines.mid(std::max<qsizetype>(0, lines.size() - fresh)).join(QLatin1Char('\n'));
                  } else if (live.value(QStringLiteral("solving")).toBool()) {
                    note.text = MainWindow::tr("No load step has ended yet.");
                  } else {
                    note.text = MainWindow::tr("No load steps solved.");
                  }
                  return note;
                },
                nullptr),
      simulate::experimentalNote(QStringLiteral("results")),
  };
  def.enabled = [this] { return isNonlinear(m_snapshot.simulationStudy(simulationStudy())); };
  def.init = [this](CommandState& state, const CommandContext&) { fillConvergence(state, simulationStudy()); };
  // A solve's progress and its end (refreshConvergence); any other change of
  // the design leaves what the panel shows.
  def.modelChanged = [this](CommandState& state, const CommandContext&) {
    const QJsonObject live = state.object(QStringLiteral("live"));
    const QString study = live.isEmpty() ? simulationStudy() : str(live, "study");
    if (!live.isEmpty() || (!study.isEmpty() && study == m_simulationSolveStudy)) {
      fillConvergence(state, study);
    }
  };
  def.build = [this](const CommandState& state, const CommandContext&) -> Built {
    if (!state.object(QStringLiteral("live")).isEmpty()) {
      return Built::of(QJsonObject());
    }
    const QJsonObject results = state.object(QStringLiteral("results"));
    if (!results.value(QStringLiteral("solved")).toBool()) {
      return Built::failure(tr("%1 has no results yet: solve it first.").arg(simulationStudy()));
    }
    if (!results.value(QStringLiteral("nonlinear")).isObject()) {
      return Built::failure(tr("%1 has no load steps: it is not a nonlinear study.").arg(simulationStudy()));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [](const CommandState&, const CommandContext&) { return true; };
  return def;
}

void MainWindow::fillConvergence(CommandState& state, const QString& study) {
  const QJsonObject before = state.object(QStringLiteral("live"));
  // A cancelled or failed solve's increments stay in the panel that showed
  // the solve; one opened later has the results' history, as ever.
  const bool live = !study.isEmpty() && str(m_convergenceLive, "study") == study &&
                    (m_convergenceLive.value(QStringLiteral("solving")).toBool() || !before.isEmpty());
  if (live) {
    QJsonObject shown = m_convergenceLive;
    const qsizetype count = shown.value(QStringLiteral("history")).toArray().size();
    const qsizetype known = before.value(QStringLiteral("history")).toArray().size();
    shown.insert(QStringLiteral("fresh"), static_cast<qint64>(count - known));
    state.setObject(QStringLiteral("live"), shown);
    if (before.isEmpty()) {
      qInfo().noquote()
          << QStringLiteral("Simulation convergence panel: %1 is being solved, %2 increment(s) so far").arg(study).arg(count);
    }
    if (count > known) {
      for (const QString& line : simulate::convergenceLines(shown).mid(known)) {
        qInfo().noquote() << QStringLiteral("Simulation convergence: %1").arg(simulate::loggedText(line));
      }
    }
    return;
  }
  state.setObject(QStringLiteral("live"), QJsonObject());
  QJsonObject results;
  try {
    results = query({{QStringLiteral("query"), QStringLiteral("simulation_results")}, {QStringLiteral("study"), study}})
                  .toObject();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Simulation results not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
  }
  state.setObject(QStringLiteral("results"), results);
  const QJsonObject nonlinear = results.value(QStringLiteral("nonlinear")).toObject();
  qInfo().noquote() << QStringLiteral("Simulation convergence panel: %1, %2 increment(s)")
                           .arg(study)
                           .arg(nonlinear.value(QStringLiteral("history")).toArray().size());
  for (const QString& line : simulate::convergenceLines(nonlinear)) {
    qInfo().noquote() << QStringLiteral("Simulation convergence: %1").arg(simulate::loggedText(line));
  }
}

void MainWindow::refreshConvergence() {
  // Also one that waits set aside under Measure (mitcad#2769).
  for (const QPointer<CommandSession>& panel : {m_session, m_overSession}) {
    if (panel && panel->def().id == QLatin1String("simulate.convergence")) {
      panel->refreshInputs();
    }
  }
}

void MainWindow::beginNonlinearSolve(const QString& study) {
  m_convergenceLive = QJsonObject();
  if (isNonlinear(m_snapshot.simulationStudy(study))) {
    m_convergenceLive = QJsonObject{{QStringLiteral("study"), study},
                                    {QStringLiteral("history"), QJsonArray()},
                                    {QStringLiteral("running"), QString()},
                                    {QStringLiteral("solving"), true}};
  }
  refreshConvergence();
}

void MainWindow::followNonlinearSolve(const QString& study, const QJsonArray& ended, const QString& running) {
  if (str(m_convergenceLive, "study") != study ||
      (ended.isEmpty() && str(m_convergenceLive, "running") == running)) {
    return;
  }
  if (!ended.isEmpty()) {
    QJsonArray history = m_convergenceLive.value(QStringLiteral("history")).toArray();
    for (const QJsonValue& value : ended) {
      QJsonObject increment = value.toObject();
      // Why it did not converge, in the interface's language.
      const QString reason = str(increment, "reason");
      if (!reason.isEmpty()) {
        increment.insert(QStringLiteral("reason"), modelMessage(userText(reason)));
      }
      history.append(increment);
    }
    m_convergenceLive.insert(QStringLiteral("history"), history);
  }
  m_convergenceLive.insert(QStringLiteral("running"), running);
  refreshConvergence();
}

void MainWindow::endNonlinearSolve(const QString& study, bool solved) {
  if (str(m_convergenceLive, "study") != study) {
    return;
  }
  if (solved) {
    m_convergenceLive = QJsonObject();
  } else {
    m_convergenceLive.insert(QStringLiteral("running"), QString());
    m_convergenceLive.insert(QStringLiteral("solving"), false);
  }
  refreshConvergence();
}

// ---------------------------------------------------------------------------
// Load–Displacement

CommandDef MainWindow::simulationCurveCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.load_displacement");
  def.name = tr("Load–Displacement");
  def.icon = QStringLiteral("equation-curve");
  def.tooltip = tr("Draws how far a point moves at each load step of the current nonlinear study");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("nonlinear"), QStringLiteral("curve"),
                  QStringLiteral("load displacement"), QStringLiteral("probe"), QStringLiteral("steps")};
  def.inputs = {
      valueInput(QStringLiteral("x"), tr("X"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("The point's X")),
      valueInput(QStringLiteral("y"), tr("Y"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("The point's Y")),
      valueInput(QStringLiteral("z"), tr("Z"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("The point's Z")),
      noteInput(QStringLiteral("curve"),
                [this](const CommandState& state) {
                  InputNote note;
                  const double x = state.value(QStringLiteral("x"));
                  const double y = state.value(QStringLiteral("y"));
                  const double z = state.value(QStringLiteral("z"));
                  if (!std::isfinite(x) || !std::isfinite(y) || !std::isfinite(z)) {
                    return note;
                  }
                  QJsonObject probe;
                  try {
                    probe = query({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                                   {QStringLiteral("study"), simulationStudy()},
                                   {QStringLiteral("at"), QJsonArray{x, y, z}}})
                                .toObject()
                                .value(QStringLiteral("probe"))
                                .toObject();
                  } catch (const std::exception&) {
                    return note;
                  }
                  const QJsonArray curve = probe.value(QStringLiteral("curve")).toArray();
                  if (curve.isEmpty()) {
                    note.text = tr("The point lies outside the study's bodies.");
                    return note;
                  }
                  const simulate::QuantityUnit length = simulate::unitsFor(lengthUnit()).length;
                  const QStringList lines = simulate::curveLines(curve, length);
                  note.text = tr("Load and displacement there:\n%1").arg(lines.join(QLatin1Char('\n')));
                  // Drawn as a chart under its lines (mitcad#3354).
                  note.chart = simulate::curveChart(curve, length);
                  return note;
                },
                nullptr),
      simulate::experimentalNote(QStringLiteral("results")),
  };
  def.enabled = [this] { return isNonlinear(m_snapshot.simulationStudy(simulationStudy())); };
  def.init = [this](CommandState& state, const CommandContext&) {
    QJsonObject results;
    try {
      results = query({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                       {QStringLiteral("study"), simulationStudy()}})
                    .toObject();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation results not read: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
    state.setObject(QStringLiteral("results"), results);
    // The place of the last step's largest displacement to start with.
    const QJsonArray cases = results.value(QStringLiteral("cases")).toArray();
    if (!cases.isEmpty()) {
      const QJsonArray at = cases.last()
                                .toObject()
                                .value(QStringLiteral("max_displacement"))
                                .toObject()
                                .value(QStringLiteral("at"))
                                .toArray();
      const char* const ids[] = {"x", "y", "z"};
      for (qsizetype k = 0; k < at.size() && k < 3; ++k) {
        state.setText(QString::fromLatin1(ids[k]), QStringLiteral("%1 mm").arg(nonlinearNumber(at.at(k).toDouble())));
      }
    }
    qInfo().noquote() << QStringLiteral("Simulation load-displacement panel: %1").arg(simulationStudy());
  };
  def.build = [this](const CommandState& state, const CommandContext&) -> Built {
    const QJsonObject results = state.object(QStringLiteral("results"));
    if (!results.value(QStringLiteral("solved")).toBool()) {
      return Built::failure(tr("%1 has no results yet: solve it first.").arg(simulationStudy()));
    }
    if (!results.value(QStringLiteral("nonlinear")).isObject()) {
      return Built::failure(tr("%1 has no load steps: it is not a nonlinear study.").arg(simulationStudy()));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QJsonArray at{state.value(QStringLiteral("x")), state.value(QStringLiteral("y")),
                        state.value(QStringLiteral("z"))};
    QJsonArray curve;
    try {
      curve = query({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                     {QStringLiteral("study"), simulationStudy()},
                     {QStringLiteral("at"), at}})
                  .toObject()
                  .value(QStringLiteral("probe"))
                  .toObject()
                  .value(QStringLiteral("curve"))
                  .toArray();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation results not read: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
    qInfo().noquote() << QStringLiteral("Simulation load-displacement of %1: %2")
                             .arg(simulationStudy(),
                                  simulate::loggedText(simulate::curveLines(curve, {QStringLiteral("mm"), 1.0})
                                                           .join(QStringLiteral("; "))));
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// A plastic body's Browser row (mitcad#3354)

void MainWindow::runPlasticBodyAction(const QString& action, const QJsonObject& study, const QString& body) {
  const QString name = str(study, "name");
  QJsonObject nonlinear = study.value(QStringLiteral("nonlinear")).toObject();
  QJsonObject entry;
  QJsonArray kept;
  for (const QJsonValue& value : nonlinear.value(QStringLiteral("plastic")).toArray()) {
    if (str(value.toObject(), "body") == body) {
      entry = value.toObject();
    } else {
      kept.append(value);
    }
  }
  if (entry.isEmpty()) {
    return;
  }
  if (action == QStringLiteral("delete")) {
    if (kept.isEmpty()) {
      nonlinear.remove(QStringLiteral("plastic"));
    } else {
      nonlinear.insert(QStringLiteral("plastic"), kept);
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                              {QStringLiteral("name"), name},
                              {QStringLiteral("nonlinear"), nonlinear}};
    if (runModelCommand(command)) {
      qInfo().noquote() << QStringLiteral("Simulation plastic body of %1 made elastic: %2").arg(name, body);
    }
    return;
  }
  if (action == QStringLiteral("edit")) {
    if (const CommandDef* def = m_registry->find(QStringLiteral("simulate.plasticity"))) {
      startFeatureCommand(*def, QString(), entry);
    }
  }
}

// ---------------------------------------------------------------------------
// A solve's steps, and the animation over them

bool MainWindow::reportNonlinearSolve(const QString& study, const QJsonObject& result) {
  const QJsonObject nonlinear = result.value(QStringLiteral("nonlinear")).toObject();
  if (nonlinear.isEmpty()) {
    return false;
  }
  qInfo().noquote() << simulate::stepsLog(study, nonlinear);
  const QString stopped = str(nonlinear, "stopped");
  if (stopped.isEmpty()) {
    return false;
  }
  // The steps solved are kept; the message says how far the load went.
  showStatus(tr("%1 stopped short of its full load: %2").arg(study, userText(stopped)), NoticeLevel::Warning);
  return true;
}

void MainWindow::animateSimulationSteps(const QJsonObject& field) {
  // Another picture, or none: the animation over time ends as well
  // (mitcad#6152).
  animateSimulationTimes(QJsonObject());
  if (m_simulationStepTimer != nullptr) {
    m_simulationStepTimer->stop();
  }
  const bool running = !m_simulationSteps.empty();
  m_simulationSteps = simulate::StepAnimation();
  if (field.isEmpty() || m_simulationShown.empty()) {
    if (running) {
      qInfo().noquote() << QStringLiteral("Simulation step animation: stopped");
    }
    return;
  }
  QJsonArray cases;
  try {
    cases = query(withStepsSoFar({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                                  {QStringLiteral("study"), str(field, "study")}}))
                .toObject()
                .value(QStringLiteral("cases"))
                .toArray();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Simulation step animation not started: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    return;
  }
  // Every step at the scale shown, so that the steps compare.
  const QString quantity = m_simulationShown.title.section(QStringLiteral(", "), 0, 0);
  std::vector<simulate::ResultsMesh> steps;
  for (const QJsonValue& value : cases) {
    const QString name = str(value.toObject(), "name");
    QJsonObject step = field;
    step.insert(QStringLiteral("query"), QStringLiteral("simulation_field"));
    step.insert(QStringLiteral("load_case"), name);
    step.insert(QStringLiteral("scale"), m_simulationShown.scale);
    // Its path on this step's shape (mitcad#8145).
    const QJsonObject along = simulationPathCurve(step, m_simulationShown.scale);
    step.remove(QStringLiteral("path"));
    try {
      simulate::ResultsMesh mesh = simulate::ResultsMesh::of(query(withStepsSoFar(step)).toObject());
      simulate::showInUnits(mesh, simulate::unitsFor(lengthUnit()));
      mesh.title = tr("%1, %2").arg(quantity, name);
      mesh.quantityTitle = quantity;
      mesh.caseTitle = name;
      mesh.current = m_simulationShown.current;
      // Colored as the still picture (mitcad#7532); on Automatic the steps
      // share the range over them all (StepAnimation).
      mesh.fixedRange = m_simulationShown.fixedRange;
      mesh.rangeMin = m_simulationShown.rangeMin;
      mesh.rangeMax = m_simulationShown.rangeMax;
      mesh.bands = m_simulationShown.bands;
      mesh.colorScale = m_simulationShown.colorScale;
      mesh.verticalBar = m_simulationShown.verticalBar;
      simulate::markPath(mesh.scene, along);
      steps.push_back(std::move(mesh));
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation step animation not started: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
      return;
    }
  }
  m_simulationSteps = simulate::StepAnimation(std::move(steps));
  if (m_simulationSteps.empty()) {
    return;
  }
  if (m_simulationStepTimer == nullptr) {
    m_simulationStepTimer = new QTimer(this);
    m_simulationStepTimer->setInterval(80);
    connect(m_simulationStepTimer, &QTimer::timeout, this, [this] {
      if (m_simulationSteps.empty()) {
        m_simulationStepTimer->stop();
        return;
      }
      m_viewer->noteModelMoves();
      m_viewer->setSimulationResults(m_simulationSteps.frame(m_simulationStepTick));
      ++m_simulationStepTick;
    });
  }
  m_simulationStepTick = 0;
  qInfo().noquote() << m_simulationSteps.log();
  // The first step at once, not after the still picture (mitcad#6728).
  m_viewer->setSimulationResults(m_simulationSteps.frame(m_simulationStepTick));
  m_simulationStepTimer->start();
}

// ---------------------------------------------------------------------------
// The load steps kept so far while a study is solved (mitcad#6969)

QJsonObject MainWindow::withStepsSoFar(QJsonObject request) const {
  const QString study = str(request, "study");
  if (!study.isEmpty() && study == m_simulationSolveStudy && isNonlinear(m_snapshot.simulationStudy(study))) {
    request.insert(QStringLiteral("so_far"), true);
  }
  return request;
}

bool MainWindow::showStepsSoFar(const QString& study) {
  if (m_session) {
    // Only into the study's Results panel, whose preview owns the view, and
    // not under its running animation; other panels keep the view.
    return !m_session->state().checked(QStringLiteral("animate_steps")) && refreshStepsPanel(study);
  }
  // Never over another study's results, nor while results are off.
  if (!m_simulationResultsOn || study != simulationStudy()) {
    return false;
  }
  if (!m_simulationShown.empty() && m_simulationShown.study == study) {
    // What the user chose to look at stays: a mesh, an earlier step, the
    // steps one after another.
    const QJsonObject display = m_simulationDisplays.value(study);
    const bool mesh = display.contains(QStringLiteral("mesh")) &&
                      (display.contains(simulate::kMeshOverSteps) ||
                       !display.value(QStringLiteral("before_solve")).toBool());
    if (mesh || str(display, "step_so_far") == simulate::kChosenStep || !m_simulationSteps.empty()) {
      return true;
    }
  }
  showSimulationStudy(study);
  return true;
}

bool MainWindow::refreshStepsPanel(const QString& study) {
  if (!m_session || m_session->def().id != QStringLiteral("simulate.results") || study != simulationStudy()) {
    return false;
  }
  QJsonObject results;
  try {
    results = query(withStepsSoFar({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                                    {QStringLiteral("study"), study}}))
                  .toObject();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Simulation results not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    return true;
  }
  return m_session->changeInputs(
      [results](CommandState& state, const CommandContext&) {
        const auto reached = [](const QJsonObject& of) {
          return of.value(QStringLiteral("so_far")).toObject().value(QStringLiteral("load")).toDouble(1.0) * 100.0;
        };
        // At the last step the slider goes on with it. An earlier step stays,
        // and so does what is typed: a load past the last step shows that
        // one, and "10" on its way to "100" is not taken away.
        const double load = state.value(QStringLiteral("load"));
        const bool last = std::abs(load - reached(state.object(QStringLiteral("results")))) <= 1e-3;
        state.setObject(QStringLiteral("results"), results);
        if (last) {
          state.setText(QStringLiteral("load"), QString::number(reached(results), 'g', 6));
          state.setValue(QStringLiteral("load"), reached(results));
        }
        return true;
      },
      QStringLiteral("load steps"));
}

void MainWindow::forgetStepsSoFar(const QString& study) {
  const auto display = m_simulationDisplays.find(study);
  if (display != m_simulationDisplays.end()) {
    display->remove(simulate::kStepSoFar);
    display->remove(simulate::kMeshOverSteps);
  }
}

void MainWindow::endStepsSoFar(const QString& study) {
  if (!isNonlinear(m_snapshot.simulationStudy(study))) {
    return;
  }
  // The solve gave nothing: the steps so far go, and what the study had
  // before comes back.
  if (!m_simulationShown.empty() && m_simulationShown.study == study && m_simulationShown.soFar > 0.0) {
    m_simulationFollowed.clear();
    clearSimulationShown();
    followSimulationResults();
  }
  refreshStepsPanel(study);
}

} // namespace mitcad
