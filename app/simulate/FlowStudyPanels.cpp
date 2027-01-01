// SPDX-License-Identifier: MIT
// The flow studies' shared panels (mitcad#6074, mitcad#6123; app/COMMANDS.md
// "The Simulate workspace: flow studies"):
//
// - a kind's Results panel: its own inputs, the present result's numbers, one
//   chart at a time (with the kept results' curves when asked), what makes
//   the numbers less sure, the method's limits, Keep Result and the Design
//   parameters section;
// - the Design parameters section: the design's parameters the study lists,
//   each with its value; a change is the ordinary parameter edit and solves
//   the study again where its solve is quick;
// - Design Parameters (the section in a panel of its own) and Keep Result.
//
// Compare Results and Parameter Range are in FlowStudyCompare.cpp.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/TestSync.hpp"
#include "ColorBands.hpp"
#include "FlowStudyPanels.hpp"
#include "mcp/LogNames.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <memory>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

// The Design parameters section's list, and its rows' inputs: the
// parameter, and its value in the input of its kind (the others hidden).
const QString kList = QStringLiteral("design_parameters");
const QString kParameter = QStringLiteral("parameter");
const QString kValueInputs[] = {QStringLiteral("length"), QStringLiteral("angle"), QStringLiteral("number")};
// The state's object with what the section shows: `study`, `listed`
// (simulation_parameters) and `all` (the parameters that can be listed).
const QString kSection = QStringLiteral("flow_parameters");

// Which of kValueInputs a parameter's unit takes; -1 for a unit without one.
int valueInputOf(const QString& unit) {
  switch (simulate::parameterKind(unit)) {
  case simulate::ParameterKind::Length:
    return 0;
  case simulate::ParameterKind::Angle:
    return 1;
  case simulate::ParameterKind::Number:
    return 2;
  case simulate::ParameterKind::None:
    break;
  }
  return -1;
}

QJsonObject parameterOf(const CommandState& state, const QString& name) {
  for (const QJsonValue& value : state.whole().object(kSection).value(QStringLiteral("all")).toArray()) {
    if (str(value.toObject(), "name") == name) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

// What keeps a listed parameter from being changed, in words; empty when
// nothing does.
QString parameterProblem(const CommandState& state, const QString& name) {
  for (const QJsonValue& value : state.whole().object(kSection).value(QStringLiteral("listed")).toArray()) {
    if (str(value.toObject(), "name") == name) {
      return modelMessage(str(value.toObject(), "problem"));
    }
  }
  return QString();
}

// The names the section's rows give, each once, in their order.
QStringList rowNames(const CommandState& state) {
  QStringList names;
  for (int row = 0; row < state.rows(kList); ++row) {
    const QString name = state.choice(CommandState::rowKey(kList, row, kParameter));
    if (!name.isEmpty() && !names.contains(name)) {
      names << name;
    }
  }
  return names;
}

QStringList listedNames(const CommandState& state) {
  QStringList names;
  for (const QJsonValue& value : state.object(kSection).value(QStringLiteral("listed")).toArray()) {
    names << str(value.toObject(), "name");
  }
  return names;
}

// The rows' values as the design has them.
void fillRowValues(CommandState& state) {
  for (int row = 0; row < state.rows(kList); ++row) {
    const QJsonObject parameter = parameterOf(state, state.choice(CommandState::rowKey(kList, row, kParameter)));
    const int input = parameter.isEmpty() ? -1 : valueInputOf(str(parameter, "unit"));
    for (int k = 0; k < 3; ++k) {
      const QString key = CommandState::rowKey(kList, row, kValueInputs[k]);
      const QString text = k == input ? str(parameter, "text") : QStringLiteral("0");
      state.setText(key, text);
      state.setExpression(key, text);
      state.setValue(key, k == input ? parameter.value(QStringLiteral("value")).toDouble() : 0.0);
    }
  }
}

// Given in English to the panels, which translate them in the "Choice"
// context.
[[maybe_unused]] const char* const kAxisChoices[] = {QT_TRANSLATE_NOOP("Choice", "Found on the Bodies"),
                                                     QT_TRANSLATE_NOOP("Choice", "Picked")};

} // namespace

// ---------------------------------------------------------------------------
// The axis of a propeller or an impeller

namespace simulate {

InputDef axisFromInput() {
  return choiceInput(QStringLiteral("axis_from"), MainWindow::tr("Axis"),
                     {{QStringLiteral("found"), QStringLiteral("Found on the Bodies")},
                      {QStringLiteral("picked"), QStringLiteral("Picked")}},
                     QStringLiteral("found"))
      .withTooltip(MainWindow::tr("What it turns about: found from the bodies' round faces, or picked"));
}

InputDef axisPickInput() {
  InputDef input = selectionInput(QStringLiteral("axis"), MainWindow::tr("Turns About"),
                                  SelectKind::Face | SelectKind::Axis | SelectKind::Edge, 0, 1)
                       .withVisible(axisPicked)
                       .withActiveWhenShown()
                       .withTooltip(MainWindow::tr("A cylindrical face, an axis or a circular edge"));
  // Hidden at the start: never what a selection made before fills.
  input.notPrimary = true;
  return input;
}

bool axisPicked(const CommandState& state) {
  return state.choice(QStringLiteral("axis_from")) == QLatin1String("picked");
}

bool axisMissing(const CommandState& state) {
  return axisPicked(state) && state.items(QStringLiteral("axis")).isEmpty() &&
         state.object(QStringLiteral("kept_axis")).isEmpty();
}

void putAxis(CommandState& state, const QJsonObject& axis) {
  state.setObject(QStringLiteral("kept_axis"), axis);
  state.setChoice(QStringLiteral("axis_from"), axis.isEmpty() ? QStringLiteral("found") : QStringLiteral("picked"));
}

} // namespace simulate

// ---------------------------------------------------------------------------
// The kinds

void MainWindow::addFlowStudyKind(const simulate::FlowStudyKind& kind) { m_flowKinds.push_back(kind); }

const simulate::FlowStudyKind* MainWindow::flowStudyKind(const QString& study) const {
  const QString kind = study.isEmpty() ? QString() : str(m_snapshot.simulationStudy(study), "kind");
  const auto found = std::find_if(m_flowKinds.begin(), m_flowKinds.end(),
                                  [&kind](const simulate::FlowStudyKind& known) { return known.kind == kind; });
  return kind.isEmpty() || found == m_flowKinds.end() ? nullptr : &*found;
}

bool MainWindow::flowResultsPanel(const QString& id) const {
  return std::any_of(m_flowKinds.begin(), m_flowKinds.end(),
                     [&id](const simulate::FlowStudyKind& kind) { return kind.resultsCommand == id; });
}

bool MainWindow::flowPanel(const QString& id) const {
  return id == QLatin1String("simulate.flow_parameters") || id == QLatin1String("simulate.compare_results") ||
         id == QLatin1String("simulate.flow_range") || id == QLatin1String("simulate.aircraft_load") ||
         std::any_of(m_flowKinds.begin(), m_flowKinds.end(), [&id](const simulate::FlowStudyKind& kind) {
           return kind.resultsCommand == id || kind.settingsCommand == id;
         });
}

QJsonObject MainWindow::flowQuery(const char* query, const QString& study, const QJsonObject& fields) {
  QJsonObject request = fields;
  request.insert(QStringLiteral("query"), QString::fromLatin1(query));
  request.insert(QStringLiteral("study"), study);
  try {
    return queryObject(request);
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("Flow study query %1 of %2 refused: %3")
                             .arg(QString::fromLatin1(query), study, logname::text(modelText(e)));
    return QJsonObject();
  }
}

bool MainWindow::showFlowStudy(const QString& study) {
  const simulate::FlowStudyKind* kind = flowStudyKind(study);
  if (kind == nullptr || !kind->show) {
    return false;
  }
  const QString why = kind->show(study, m_simulationDisplays.value(study).value(QStringLiteral("flow")).toObject());
  if (!why.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Simulation results of %1 not shown: %2").arg(study, logname::text(why));
  }
  return why.isEmpty();
}

void MainWindow::refreshFlowPanel() {
  // Its inputs read the design: once a job that computes it has ended (a
  // cancel comes at any time, mitcad#6426).
  if (!modelReadableNow()) {
    whenIdle(this, [this] { refreshFlowPanel(); });
    return;
  }
  if (m_session && flowPanel(m_session->def().id)) {
    m_session->refreshInputs();
    m_session->previewAgain();
  }
}

void MainWindow::showFlowSetting(const simulate::ResultsMesh& mesh) {
  if (!mesh.empty()) {
    m_flowSettingShown = true;
    simulate::ResultsMesh setting = mesh;
    setting.setting = true;
    setSimulationShown(setting);
    return;
  }
  if (!m_flowSettingShown) {
    return;
  }
  m_flowSettingShown = false;
  clearSimulationShown();
  // The current study's results again while they are on, once the panel's
  // own event is over.
  TestSync::singleShot(0, this, [this] {
    if (!m_flowSettingShown) {
      m_simulationFollowed.clear();
      followSimulationResults();
    }
  });
}

// ---------------------------------------------------------------------------
// The Design parameters section

std::vector<InputDef> MainWindow::flowParameterInputs() {
  const auto choices = [](const CommandState& row) {
    QVector<QPair<QString, QString>> options = {{QString(), MainWindow::tr("Choose a parameter")}};
    for (const QJsonValue& value : row.whole().object(kSection).value(QStringLiteral("all")).toArray()) {
      const QString name = str(value.toObject(), "name");
      options.append(qMakePair(name, name));
    }
    // A listed one the design has lost, or that an expression drives now.
    const QString own = row.choice(kParameter);
    if (!own.isEmpty() && parameterOf(row, own).isEmpty()) {
      options.append(qMakePair(own, own));
    }
    return options;
  };
  // A value committed: the changed ones go into the design.
  const auto committed = [this](CommandState& state, const CommandContext&) {
    QJsonObject values;
    for (int row = 0; row < state.rows(kList); ++row) {
      const QString name = state.choice(CommandState::rowKey(kList, row, kParameter));
      const QJsonObject parameter = parameterOf(state, name);
      const int input = parameter.isEmpty() ? -1 : valueInputOf(str(parameter, "unit"));
      if (input < 0) {
        continue;
      }
      const QString key = CommandState::rowKey(kList, row, kValueInputs[input]);
      const double value = state.value(key);
      const double before = parameter.value(QStringLiteral("value")).toDouble();
      if (std::isfinite(value) && std::abs(value - before) > 1e-9 * std::max(1.0, std::abs(before))) {
        values.insert(name, value); // mm, radians or plain, as the command takes a number
      }
    }
    if (!values.isEmpty()) {
      applyFlowParameters(str(state.object(kSection), "study"), false, {}, values);
    }
  };
  const auto value = [&](int input, const QString& label, ValueKind kind) {
    return valueInput(kValueInputs[input], label, kind, QStringLiteral("0"))
        .withVisible([input](const CommandState& row) {
          const QJsonObject parameter = parameterOf(row, row.choice(kParameter));
          return !parameter.isEmpty() && valueInputOf(str(parameter, "unit")) == input;
        })
        .withOnCommit(committed)
        .withoutMakeDefault()
        .withTooltip(tr("The parameter's value in the design: a change edits the design itself"));
  };
  return {listInput(kList, tr("Design Parameters"),
                    {choiceInput(kParameter, tr("Parameter"), {}, QString())
                         .withChoices(choices)
                         .withOnChange([](CommandState& state, const CommandContext&) { fillRowValues(state); })
                         .withRowNote([](const CommandState& row, const CommandContext&) {
                           return parameterProblem(row, row.choice(kParameter));
                         })
                         .withTooltip(tr("A parameter of the design to change from this study")),
                     value(0, tr("Value"), ValueKind::Length), value(1, tr("Value"), ValueKind::Angle),
                     value(2, tr("Value"), ValueKind::Unitless)},
                    tr("Add Parameter"), tr("Parameter %1"), 0)
              .withHeading(tr("Design parameters"))
              .withTooltip(tr("The design's parameters changed from this study, kept with it"))};
}

void MainWindow::fillFlowParameters(CommandState& state, const QString& study) {
  const QJsonArray listed =
      flowQuery("simulation_parameters", study).value(QStringLiteral("parameters")).toArray();
  QStringList names;
  for (const QJsonValue& value : listed) {
    names << str(value.toObject(), "name");
  }
  // Those one can add: a number of its own that no expression drives. The
  // user's parameters, or in a design without any its dimensions.
  QJsonArray user;
  QJsonArray other;
  for (const QJsonValue& value : queryArray(QStringLiteral("parameters"))) {
    const QJsonObject parameter = value.toObject();
    if (!parameter.value(QStringLiteral("dependencies")).toArray().isEmpty() ||
        !parameter.value(QStringLiteral("value")).isDouble() || valueInputOf(str(parameter, "unit")) < 0) {
      continue;
    }
    const QJsonObject row{{QStringLiteral("name"), parameter.value(QStringLiteral("name"))},
                          {QStringLiteral("unit"), parameter.value(QStringLiteral("unit"))},
                          {QStringLiteral("value"), parameter.value(QStringLiteral("value"))},
                          {QStringLiteral("text"), parameter.value(QStringLiteral("text"))}};
    if (str(parameter, "kind") == QLatin1String("user") || names.contains(str(parameter, "name"))) {
      user.append(row);
    } else {
      other.append(row);
    }
  }
  state.setObject(kSection, {{QStringLiteral("study"), study},
                             {QStringLiteral("listed"), listed},
                             {QStringLiteral("all"), user.isEmpty() ? other : user}});
  // A row just added, whose parameter is still to be chosen, stays.
  int open = 0;
  for (int row = 0; row < state.rows(kList); ++row) {
    open += state.choice(CommandState::rowKey(kList, row, kParameter)).isEmpty() ? 1 : 0;
  }
  const int count = static_cast<int>(names.size());
  state.setRows(kList, count + open);
  for (int row = 0; row < count + open; ++row) {
    state.setChoice(CommandState::rowKey(kList, row, kParameter), names.value(row));
  }
  fillRowValues(state);
}

void MainWindow::followFlowParameters(const CommandState& state) {
  const QString study = str(state.object(kSection), "study");
  const QStringList names = rowNames(state);
  if (!study.isEmpty() && names != listedNames(state)) {
    applyFlowParameters(study, true, names, {});
  }
}

void MainWindow::applyFlowParameters(const QString& study, bool list, const QStringList& names,
                                     const QJsonObject& values) {
  TestSync::singleShot(0, this, [this, study, list, names, values] {
    if (modelBusy()) {
      m_documentSession->whenIdle(
          this, [this, study, list, names, values] { applyFlowParameters(study, list, names, values); });
      return;
    }
    if (m_snapshot.simulationStudy(study).isEmpty()) {
      return;
    }
    if (list) {
      QStringList before;
      for (const QJsonValue& value :
           flowQuery("simulation_parameters", study).value(QStringLiteral("parameters")).toArray()) {
        before << str(value.toObject(), "name");
      }
      if (before != names) {
        const bool done = runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_simulation_parameters")},
                                           {QStringLiteral("name"), study},
                                           {QStringLiteral("parameters"), QJsonArray::fromStringList(names)}});
        qInfo().noquote() << QStringLiteral("Flow study %1 parameters %2: %3")
                                 .arg(study, done ? QStringLiteral("listed") : QStringLiteral("refused"),
                                      done ? names.join(QStringLiteral(", ")) : logname::text(m_lastError));
      }
    }
    if (!values.isEmpty()) {
      const bool done = runModelCommand({{QStringLiteral("cmd"), QStringLiteral("change_simulation_parameters")},
                                         {QStringLiteral("name"), study},
                                         {QStringLiteral("values"), values}});
      qInfo().noquote() << QStringLiteral("Flow study %1 parameters %2: %3")
                               .arg(study, done ? QStringLiteral("changed") : QStringLiteral("refused"),
                                    done ? QString::fromUtf8(compactJson(values)) : logname::text(m_lastError));
      if (done) {
        solveFlowStudyAgain(study);
      }
    }
    refreshFlowPanel();
  });
}

void MainWindow::solveFlowStudyAgain(const QString& study) {
  // An airflow waits for Solve, and a study that was never solved has its
  // settings to be made first.
  if (!simulate::solvesAtOnce(str(m_snapshot.simulationStudy(study), "kind")) || !simulationStudySolved(study)) {
    return;
  }
  if (m_simulationSolve && m_simulationSolveStudy == study) {
    m_flowSolveAgain = study; // of the design before this change
    return;
  }
  solveSimulationInBackground(study);
}

bool MainWindow::flowStudySolving(const QString& study, const QJsonObject& progress) {
  const simulate::FlowStudyKind* kind = flowStudyKind(study);
  return kind != nullptr && kind->solving && kind->solving(study, progress);
}

bool MainWindow::flowStudySolved(const QString& study, const QJsonObject& answer) {
  const simulate::FlowStudyKind* kind = flowStudyKind(study);
  // A fatigue study has a kind of its own here too (mitcad#6150).
  if (kind == nullptr && !simulate::isFlowKind(str(m_snapshot.simulationStudy(study), "kind"))) {
    return false;
  }
  if (kind == nullptr || !kind->solved || !kind->solved(study, answer)) {
    showStatus(tr("%1 solved: Results shows its numbers and curves.").arg(study), NoticeLevel::Success);
  }
  return true;
}

// ---------------------------------------------------------------------------
// Results

CommandDef MainWindow::flowResultsCommand(const simulate::FlowResults& results) {
  CommandDef def;
  def.id = results.id;
  def.name = results.name;
  def.icon = QStringLiteral("simulate-results");
  def.tooltip = results.tooltip;
  def.keywords = results.keywords + QStringList{QStringLiteral("simulation"), QStringLiteral("results"),
                                                QStringLiteral("chart"), QStringLiteral("curve")};
  const QString kind = results.kind;
  // The comparison whose present result the panel shows: the last current
  // one, also while the design has changed since.
  const auto shown = [kind](const CommandState& state) {
    return simulate::FlowComparison(state.object(QStringLiteral("shown")), kind);
  };
  const auto outOfDate = [](const CommandState& state) {
    const QJsonObject answer = state.object(QStringLiteral("results"));
    return answer.value(QStringLiteral("solved")).toBool() && !answer.value(QStringLiteral("current")).toBool();
  };
  for (const InputDef& input : results.inputs) {
    def.inputs.push_back(input);
  }
  def.inputs.push_back(
      noteInput(
          QStringLiteral("stale"),
          [this](const CommandState&) {
            InputNote note;
            const bool solving = m_simulationSolve && m_simulationSolveStudy == simulationStudy();
            note.notice = solving ? tr("The design changed: solving it again.")
                                  : tr("The design changed since these results were solved.");
            note.noticeLevel = solving ? NoticeLevel::Information : NoticeLevel::Warning;
            if (!solving) {
              note.actions = {tr("Solve")};
            }
            return note;
          },
          [this](int, const CommandState&, const CommandContext&) {
            runSimulationAction(QStringLiteral("solve"), simulationStudy());
          })
          .withVisible(outOfDate));
  def.inputs.push_back(noteInput(
      QStringLiteral("numbers"),
      [this, shown, lines = results.lines](const CommandState& state) {
        InputNote note;
        const simulate::Units units = simulate::unitsFor(lengthUnit());
        const simulate::FlowComparison comparison = shown(state);
        for (const QStringList& number : comparison.numberLines(comparison.presentRow(), units)) {
          NoteTable::Line line;
          line.name = number.value(0);
          line.cells = {number.value(1)};
          note.table.lines.push_back(line);
        }
        if (lines) {
          note.text = lines(state.object(QStringLiteral("results")), units).join(QLatin1Char('\n'));
        }
        return note;
      },
      nullptr));
  def.inputs.push_back(choiceInput(QStringLiteral("chart"), tr("Chart"), {}, QString())
                           .withChoices([shown](const CommandState& state) {
                             QVector<QPair<QString, QString>> choices;
                             for (const simulate::FlowCurveChoice& curve : shown(state).curves()) {
                               choices.append(qMakePair(curve.key, curve.label));
                             }
                             return choices;
                           })
                           .withHeading(tr("Chart"))
                           .withVisible([shown](const CommandState& state) { return !shown(state).curves().empty(); })
                           .withTooltip(tr("The curve drawn, a ring at the study's own operating point")));
  def.inputs.push_back(checkInput(QStringLiteral("kept_curves"), tr("Kept Results"))
                           .withVisible([shown](const CommandState& state) { return shown(state).rows() > 1; })
                           .withTooltip(tr("Draws the kept results' curves dashed beside the present one")));
  def.inputs.push_back(noteInput(
      QStringLiteral("curve"),
      [this, shown](const CommandState& state) {
        InputNote note;
        const simulate::FlowComparison comparison = shown(state);
        note.chart = comparison.chart(state.choice(QStringLiteral("chart")), simulate::unitsFor(lengthUnit()),
                                      state.checked(QStringLiteral("kept_curves")) ? -1 : comparison.presentRow());
        return note;
      },
      nullptr));
  for (const InputDef& chart : results.charts) {
    def.inputs.push_back(chart);
  }
  // What makes these numbers less sure, then what the method leaves out.
  const auto words = [](const CommandState& state, const char* key) {
    QStringList lines;
    for (const QJsonValue& value : state.object(QStringLiteral("results")).value(QLatin1String(key)).toArray()) {
      lines << modelMessage(value.toString());
    }
    return lines;
  };
  def.inputs.push_back(noteInput(
                           QStringLiteral("warnings"),
                           [words](const CommandState& state) {
                             InputNote note;
                             note.notice = words(state, "warnings").join(QLatin1Char('\n'));
                             note.noticeLevel = NoticeLevel::Warning;
                             return note;
                           },
                           nullptr)
                           .withVisible([words](const CommandState& state) { return !words(state, "warnings").isEmpty(); }));
  def.inputs.push_back(noteInput(
                           QStringLiteral("keep"),
                           [](const CommandState& state) {
                             InputNote note;
                             const bool current = state.object(QStringLiteral("results"))
                                                      .value(QStringLiteral("current"))
                                                      .toBool();
                             note.text = current ? QString() : tr("Only a result of the design as it is can be kept.");
                             if (current) {
                               note.actions = {tr("Keep Result")};
                             }
                             return note;
                           },
                           [this](int, const CommandState&, const CommandContext&) {
                             keepFlowResult(simulationStudy(), QString());
                           })
                           .withTooltip(tr("Keeps the numbers, the curves and the parameters' values under a name")));
  def.inputs.push_back(noteInput(
                           QStringLiteral("limits"),
                           [words](const CommandState& state) {
                             InputNote note;
                             note.text = words(state, "limits").join(QLatin1Char('\n'));
                             return note;
                           },
                           nullptr)
                           .withHeading(tr("What this estimate leaves out"))
                           .withVisible([words](const CommandState& state) { return !words(state, "limits").isEmpty(); }));
  if (results.designParameters) {
    for (const InputDef& input : flowParameterInputs()) {
      def.inputs.push_back(input);
    }
  }
  // Palette among the kind's inputs (mitcad#6725).
  const bool scales = std::any_of(results.inputs.begin(), results.inputs.end(),
                                  [](const InputDef& input) { return input.id == QLatin1String("colors"); });
  const auto fill = [this, own = results.fill, parameters = results.designParameters,
                     scales](CommandState& state, bool opening) {
    const QString study = simulationStudy();
    // Read from the results folder when the session has none (mitcad#5924).
    const QJsonObject answer =
        flowQuery("simulation_results", study, {{QStringLiteral("cache"), simulationCacheFolder()}});
    state.setObject(QStringLiteral("results"), answer);
    const QJsonObject comparison = flowQuery("simulation_comparison", study);
    if (opening || str(comparison, "present") == QLatin1String("current")) {
      state.setObject(QStringLiteral("shown"), comparison);
    }
    if (opening && state.choice(QStringLiteral("chart")).isEmpty()) {
      const std::vector<simulate::FlowCurveChoice> curves =
          simulate::FlowComparison(state.object(QStringLiteral("shown"))).curves();
      if (!curves.empty()) {
        state.setChoice(QStringLiteral("chart"), curves.front().key);
      }
    }
    if (parameters) {
      fillFlowParameters(state, study);
    }
    if (scales && opening) {
      // As the study showed it last.
      const QJsonObject last = m_simulationDisplays.value(study).value(QStringLiteral("flow")).toObject();
      state.setChoice(QStringLiteral("colors"), simulate::colorScaleKey(simulate::colorScaleOf(str(last, "colors"))));
    }
    if (own) {
      own(state, answer, opening);
    }
    qInfo().noquote() << QStringLiteral("Simulation results panel: %1, %2")
                             .arg(study, !answer.value(QStringLiteral("solved")).toBool() ? QStringLiteral("not solved")
                                         : answer.value(QStringLiteral("current")).toBool()
                                             ? QStringLiteral("solved")
                                             : QStringLiteral("out of date"));
  };
  def.init = [fill](CommandState& state, const CommandContext&) { fill(state, true); };
  def.modelChanged = [fill](CommandState& state, const CommandContext&) { fill(state, false); };
  def.build = [this, display = results.display, parameters = results.designParameters, scales](
                  const CommandState& state, const CommandContext&) -> Built {
    if (parameters) {
      followFlowParameters(state);
    }
    if (!state.object(QStringLiteral("results")).value(QStringLiteral("solved")).toBool()) {
      return Built::failure(tr("%1 has no results yet: solve it first.").arg(simulationStudy()));
    }
    // Of the kinds whose picture has them.
    if (const QString why = simulate::bandsProblem(state); !why.isEmpty()) {
      return Built::failure(why, QStringLiteral("bands"));
    }
    QJsonObject flow = display ? display(state) : QJsonObject();
    if (scales) {
      flow.insert(QStringLiteral("colors"), state.choice(QStringLiteral("colors")));
    }
    return Built::of(QJsonObject{{QStringLiteral("study"), simulationStudy()}, {QStringLiteral("flow"), flow}});
  };
  def.acceptPreview = [this](const QJsonObject& field) {
    if (field.isEmpty()) {
      if (!m_simulationKept) {
        clearSimulationShown();
      }
      return QString();
    }
    m_simulationKept = false;
    const QString study = str(field, "study");
    // What the study's eye and its tab show again (mitcad#5924).
    m_simulationDisplays.insert(study, field);
    const simulate::FlowStudyKind* own = flowStudyKind(study);
    return own != nullptr && own->show ? own->show(study, field.value(QStringLiteral("flow")).toObject()) : QString();
  };
  def.accept = [this](const CommandState&, const CommandContext&) {
    if (m_simulationShown.empty()) {
      return false;
    }
    m_simulationKept = true;
    if (!m_simulationResultsOn) {
      m_simulationResultsOn = true;
      qInfo().noquote() << QStringLiteral("Simulation results switch: on by Results");
    }
    qInfo().noquote() << QStringLiteral("Simulation results kept in the view: %1").arg(m_simulationShown.study);
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Kept results

bool MainWindow::keepFlowResult(const QString& study, const QString& name) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("keep_simulation_result")}, {QStringLiteral("name"), study}};
  if (!name.isEmpty()) {
    command.insert(QStringLiteral("result"), name);
  }
  QJsonObject answer;
  if (!runModelCommand(command, &answer)) {
    qInfo().noquote() << QStringLiteral("Flow study %1 result not kept: %2").arg(study, logname::text(m_lastError));
    return false;
  }
  const QString kept = str(answer, "result");
  qInfo().noquote() << QStringLiteral("Flow study %1 result kept: %2").arg(study, kept);
  updateActions(); // Compare Results has something to compare
  refreshFlowPanel();
  showStatus(tr("Kept as %1: Compare Results shows the kept results side by side.").arg(kept), NoticeLevel::Success);
  return true;
}

bool MainWindow::renameFlowResult(const QString& study, const QString& result, const QString& name) {
  const bool done = runModelCommand({{QStringLiteral("cmd"), QStringLiteral("rename_simulation_result")},
                                     {QStringLiteral("name"), study},
                                     {QStringLiteral("result"), result},
                                     {QStringLiteral("new_name"), name}});
  qInfo().noquote() << (done ? QStringLiteral("Flow study %1 result renamed: %2 to %3").arg(study, result, name)
                             : QStringLiteral("Flow study %1 result not renamed: %2").arg(study, logname::text(m_lastError)));
  refreshFlowPanel();
  return done;
}

bool MainWindow::deleteFlowResult(const QString& study, const QString& result) {
  const bool done = runModelCommand({{QStringLiteral("cmd"), QStringLiteral("delete_simulation_result")},
                                     {QStringLiteral("name"), study},
                                     {QStringLiteral("result"), result}});
  qInfo().noquote() << (done ? QStringLiteral("Flow study %1 result deleted: %2").arg(study, result)
                             : QStringLiteral("Flow study %1 result not deleted: %2").arg(study, logname::text(m_lastError)));
  if (done) {
    updateActions();
  }
  refreshFlowPanel();
  return done;
}

bool MainWindow::useFlowValues(const QString& study, const QString& result, int step) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("use_simulation_values")}, {QStringLiteral("name"), study}};
  if (result.isEmpty()) {
    command.insert(QStringLiteral("step"), step);
  } else {
    command.insert(QStringLiteral("result"), result);
  }
  QJsonObject answer;
  if (!runModelCommand(command, &answer)) {
    qInfo().noquote() << QStringLiteral("Flow study %1 values not used: %2").arg(study, logname::text(m_lastError));
    return false;
  }
  QStringList changed;
  for (const QJsonValue& name : answer.value(QStringLiteral("changed")).toArray()) {
    changed << name.toString();
  }
  qInfo().noquote() << QStringLiteral("Flow study %1 values used: %2: %3")
                           .arg(study, result.isEmpty() ? QStringLiteral("step %1").arg(step) : result,
                                changed.isEmpty() ? QStringLiteral("none changed") : changed.join(QStringLiteral(", ")));
  showStatus(changed.isEmpty() ? tr("The design has these values already.") : tr("The design has these values now."),
             NoticeLevel::Success);
  if (!changed.isEmpty()) {
    solveFlowStudyAgain(study);
  }
  refreshFlowPanel();
  return true;
}

// ---------------------------------------------------------------------------
// Design Parameters and Keep Result

CommandDef MainWindow::flowParametersCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.flow_parameters");
  def.name = tr("Design Parameters");
  def.icon = QStringLiteral("parameters");
  def.tooltip = tr("Changes the design's parameters from the current study and solves it again");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("parameters"), QStringLiteral("optimize"),
                  QStringLiteral("design")};
  // Each change is an undo step of its own: Close keeps them.
  def.closeOnly = true;
  for (const InputDef& input : flowParameterInputs()) {
    def.inputs.push_back(input);
  }
  def.inputs.push_back(noteInput(
      QStringLiteral("info"),
      [this](const CommandState& state) {
        InputNote note;
        note.text = state.rows(kList) == 0
                        ? tr("Add the parameters whose effect on the results you want to see.")
                    : str(m_snapshot.simulationStudy(simulationStudy()), "kind") == QLatin1String("loudspeaker")
                        ? tr("A change edits the design, and Box Response follows at once. Solve then shows its effect on "
                             "the rest.")
                    : simulate::solvesAtOnce(str(m_snapshot.simulationStudy(simulationStudy()), "kind"))
                        ? tr("A change edits the design and solves the study again.")
                        : tr("A change edits the design. Solve then shows its effect.");
        return note;
      },
      nullptr));
  def.init = [this](CommandState& state, const CommandContext&) { fillFlowParameters(state, simulationStudy()); };
  def.modelChanged = def.init;
  def.build = [this](const CommandState& state, const CommandContext&) -> Built {
    followFlowParameters(state);
    return Built::of(QJsonObject());
  };
  def.accept = [](const CommandState&, const CommandContext&) { return true; };
  return def;
}

CommandDef MainWindow::flowKeepCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.keep_result");
  def.name = tr("Keep Result");
  def.icon = QStringLiteral("simulate-keep");
  def.tooltip = tr("Keeps the current study's present result under a name to compare others with");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("results"), QStringLiteral("compare"),
                  QStringLiteral("save"), QStringLiteral("keep")};
  def.inputs = {textInput(QStringLiteral("name"), tr("Name"))
                    .withTooltip(tr("The kept result's name; empty: the next free Result and a number"))};
  def.init = [this](CommandState& state, const CommandContext&) {
    const QJsonArray kept =
        m_snapshot.simulationStudy(simulationStudy()).value(QStringLiteral("kept_results")).toArray();
    // The name the model gives one kept without a name.
    int number = 1;
    while (kept.contains(QStringLiteral("Result %1").arg(number))) {
      ++number;
    }
    state.setText(QStringLiteral("name"), QStringLiteral("Result %1").arg(number));
  };
  def.build = [](const CommandState&, const CommandContext&) -> Built { return Built::of(QJsonObject()); };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    return keepFlowResult(simulationStudy(), state.text(QStringLiteral("name")).trimmed());
  };
  return def;
}

void MainWindow::registerFlowStudyCommands() {
  m_registry->add(flowParametersCommand());
  m_registry->add(flowKeepCommand());
  m_registry->add(flowCompareCommand());
  m_registry->add(flowRangeCommand());
  CommandDef cancel;
  cancel.id = QStringLiteral("simulate.cancel_range");
  cancel.name = tr("Cancel Range");
  cancel.icon = QStringLiteral("cancel");
  cancel.tooltip = tr("Stops the parameter range that is being solved and keeps its finished steps");
  cancel.kind = CommandDef::Kind::Action;
  cancel.mode = CommandDef::Mode::Model;
  cancel.keywords = {QStringLiteral("simulation"), QStringLiteral("range"), QStringLiteral("stop")};
  // Disabled once clicked, until the range has stopped (mitcad#6426).
  cancel.enabled = [this] { return m_flowRange != nullptr && !m_flowRangeCanceling; };
  cancel.disabledReason = [this] {
    if (m_flowRange == nullptr) {
      return tr("no parameter range is being solved");
    }
    return m_flowRangeCanceling ? tr("the parameter range is being stopped") : QString();
  };
  // Also while a panel is open, as Parameter Range itself is when its range
  // starts, or the model computes: Solve's button is this then too, and stops
  // the range as Cancel beside its progress does (mitcad#6426).
  cancel.duringCommands = true;
  cancel.whileModelBusy = true;
  cancel.run = [this] { cancelFlowRange(); };
  m_registry->add(cancel);
}

} // namespace mitcad
