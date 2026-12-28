// SPDX-License-Identifier: MIT
// Fatigue studies in the Simulate workspace (mitcad#6150, app/COMMANDS.md
// "The Simulate workspace: Fatigue"; core/model-api/src/reference/simulation.md
// "Simulation studies: fatigue"):
//
// - Load Cycles: what happens to the part and how many times, each row a load
//   case of the static study reversed, from zero to full, by a ratio, between
//   two load cases, or by a history from a file;
// - Fatigue Settings: the stress that is counted, the mean stress, and what
//   makes the part weaker than the material's smooth specimen, with what each
//   factor does and the S-N curve they give, worked out anew at each change;
// - Fatigue Results: the verdict, the life, the damage and the safety factor
//   on the bodies, each body's numbers, its S-N curve with the load cycles on
//   it, and what the life leaves out.
//
// The study is one of m_flowKinds, whose hooks (its picture, its Results
// panel, the end of a solve) are not only a flow study's; it is no flow study
// (simulate::isFlowKind). It may count a vibration study's stress instead of a
// static study's (mitcad#6852): that swings, so its cycles are fully reversed.
// Its words and tables are in FatigueResults.cpp.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "FatigueResults.hpp"
#include "FlowStudyPanels.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"
#include "VibrationResults.hpp"
#include "mcp/LogNames.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <memory>

#include <QCoreApplication>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

const QString kFatigue = QStringLiteral("fatigue");
// Load Cycles' list and its rows' inputs.
const QString kEvents = QStringLiteral("events");
const QString kType = QStringLiteral("type");
const QString kLoadCase = QStringLiteral("load_case");
const QString kOther = QStringLiteral("other");
const QString kRatio = QStringLiteral("ratio");
const QString kHistory = QStringLiteral("history");
const QString kColumn = QStringLiteral("column");
const QString kCycles = QStringLiteral("cycles");
// The simulation_fatigue_curve answer the panels keep.
const QString kCurve = QStringLiteral("curve");

// The choices' labels, given in English to the panels, which translate them
// in the "Choice" context.
[[maybe_unused]] const char* const kFatigueChoices[] = {
    // How a load repeats.
    QT_TRANSLATE_NOOP("Choice", "Fully Reversed"),
    QT_TRANSLATE_NOOP("Choice", "From Zero to Full"),
    QT_TRANSLATE_NOOP("Choice", "By a Ratio"),
    QT_TRANSLATE_NOOP("Choice", "Between Two Load Cases"),
    QT_TRANSLATE_NOOP("Choice", "History from a File"),
    QT_TRANSLATE_NOOP("Choice", "Choose a load case"),
    QT_TRANSLATE_NOOP("Choice", "Choose a column"),
    // The stress counted and the mean stress.
    QT_TRANSLATE_NOOP("Choice", "Signed Von Mises"),
    QT_TRANSLATE_NOOP("Choice", "Largest Principal"),
    QT_TRANSLATE_NOOP("Choice", "Goodman"),
    QT_TRANSLATE_NOOP("Choice", "Gerber"),
    QT_TRANSLATE_NOOP("Choice", "Soderberg"),
    QT_TRANSLATE_NOOP("Choice", "Not Counted"),
    // The surface.
    QT_TRANSLATE_NOOP("Choice", "Polished"),
    QT_TRANSLATE_NOOP("Choice", "Ground Smooth"),
    QT_TRANSLATE_NOOP("Choice", "Machined"),
    QT_TRANSLATE_NOOP("Choice", "Hot Rolled"),
    QT_TRANSLATE_NOOP("Choice", "As Forged"),
    // What bends or pulls the part.
    QT_TRANSLATE_NOOP("Choice", "Bending"),
    QT_TRANSLATE_NOOP("Choice", "Pull and Push"),
    QT_TRANSLATE_NOOP("Choice", "Twisting"),
    QT_TRANSLATE_NOOP("Choice", "50\u00a0%"),
    QT_TRANSLATE_NOOP("Choice", "90\u00a0%"),
    QT_TRANSLATE_NOOP("Choice", "95\u00a0%"),
    QT_TRANSLATE_NOOP("Choice", "99\u00a0%"),
    QT_TRANSLATE_NOOP("Choice", "99.9\u00a0%"),
    QT_TRANSLATE_NOOP("Choice", "99.99\u00a0%"),
    // What the view shows.
    QT_TRANSLATE_NOOP("Choice", "Life"),
    QT_TRANSLATE_NOOP("Choice", "Damage"),
    QT_TRANSLATE_NOOP("Choice", "Fatigue safety factor"),
    QT_TRANSLATE_NOOP("Choice", "Equivalent alternating stress")};

Choices fatigueQuantities() {
  return {{QStringLiteral("life"), QStringLiteral("Life")},
          {QStringLiteral("damage"), QStringLiteral("Damage")},
          {QStringLiteral("fatigue_safety_factor"), QStringLiteral("Fatigue safety factor")},
          {QStringLiteral("equivalent_alternating_stress"), QStringLiteral("Equivalent alternating stress")}};
}

QString quantityName(const QString& id) {
  for (const auto& [key, label] : fatigueQuantities()) {
    if (key == id) {
      return QCoreApplication::translate("Choice", label.toUtf8().constData());
    }
  }
  return id;
}

QString fatigueNumber(double value) { return QString::number(value, 'g', 12); }

bool typedNumber(const CommandState& state, const QString& id) {
  return !state.text(id).trimmed().isEmpty() && std::isfinite(state.value(id));
}

QString rowKey(int row, const QString& input) { return CommandState::rowKey(kEvents, row, input); }

// Whether a row is of a type ("history").
bool rowIs(const CommandState& row, const char* type) { return row.choice(kType) == QLatin1String(type); }

// Whether the stress is a vibration study's, as the panel read it.
bool swings(const CommandState& state) {
  return state.whole().object(kCurve).value(QStringLiteral("swings")).toBool();
}

// The static study's load cases, as the panel read them.
QStringList loadCases(const CommandState& state) {
  QStringList names;
  for (const QJsonValue& name : state.whole().object(kCurve).value(QStringLiteral("load_cases")).toArray()) {
    names << name.toString();
  }
  return names;
}

// A row's load cases to choose from; one the static study has lost stays
// among them until another is chosen.
Choices loadCaseChoices(const CommandState& row, const QString& input) {
  const QStringList names = loadCases(row);
  Choices choices = {{QString(), names.size() == 1 ? names.first() : QStringLiteral("Choose a load case")}};
  for (const QString& name : names) {
    if (names.size() > 1) {
      choices.append(qMakePair(name, name));
    }
  }
  const QString own = row.choice(input);
  if (!own.isEmpty() && !names.contains(own)) {
    choices.append(qMakePair(own, own));
  }
  return choices;
}

// A row's file and what was read of it: its name, how many turning points
// it has and the least and the most of them.
QString historyText(const QJsonObject& history) {
  const QJsonArray factors = history.value(QStringLiteral("factors")).toArray();
  if (factors.isEmpty()) {
    return history.value(QStringLiteral("columns")).toArray().size() > 1
               ? MainWindow::tr("%1 has several columns: choose the one that holds the load.").arg(str(history, "file"))
               : MainWindow::tr("A CSV file with the load over time, as times the load case.");
  }
  double lowest = factors.first().toDouble();
  double highest = lowest;
  for (const QJsonValue& value : factors) {
    lowest = std::min(lowest, value.toDouble());
    highest = std::max(highest, value.toDouble());
  }
  const QString file = str(history, "file");
  return MainWindow::tr("%1: %n turning point(s), from %2 to %3 times the load.", nullptr,
                        static_cast<int>(factors.size()))
      .arg(file.isEmpty() ? MainWindow::tr("History") : file, QString::number(lowest, 'g', 3),
           QString::number(highest, 'g', 3));
}

QStringList messageLines(const QJsonValue& messages) {
  QStringList lines;
  for (const QJsonValue& value : messages.toArray()) {
    lines << modelMessage(value.toString());
  }
  return lines;
}

// The body a Results panel tells of: the chosen one, else the first to
// crack.
QJsonObject shownBody(const CommandState& state) {
  const QJsonArray bodies = state.object(QStringLiteral("results")).value(QStringLiteral("bodies")).toArray();
  bool number = false;
  const int index = state.choice(QStringLiteral("body")).toInt(&number);
  const int worst = state.object(QStringLiteral("results")).value(QStringLiteral("worst_body")).toInt();
  return bodies.at(number && index < bodies.size() ? index : worst).toObject();
}

} // namespace

void MainWindow::registerSimulateFatigueCommands() {
  simulate::FlowStudyKind kind;
  kind.kind = kFatigue;
  kind.resultsCommand = QStringLiteral("simulate.fatigue_results");
  kind.settingsCommand = QStringLiteral("simulate.fatigue_settings");
  kind.show = [this](const QString& study, const QJsonObject& display) { return showFatigueResults(study, display); };
  kind.solved = [this](const QString& study, const QJsonObject& answer) {
    const QString verdict = str(answer, "verdict");
    const QJsonValue repeats = answer.value(QStringLiteral("repeats"));
    const bool cracks = repeats.isDouble() && repeats.toDouble() < 1.0;
    qInfo().noquote() << QStringLiteral("Fatigue solved: %1: %2").arg(study, verdict);
    showStatus(tr("%1 solved: %2.").arg(study, modelMessage(verdict)),
               cracks ? NoticeLevel::Warning : NoticeLevel::Success);
    return true;
  };
  addFlowStudyKind(kind);
  m_registry->add(fatigueCyclesCommand());
  m_registry->add(fatigueSettingsCommand());
  m_registry->add(fatigueResultsCommand());
}

QJsonObject MainWindow::fatigueValues(const QString& study) const {
  return m_snapshot.simulationStudy(study).value(kFatigue).toObject();
}

bool MainWindow::putFatigue(const QString& study, const QJsonObject& values) {
  if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                        {QStringLiteral("name"), study},
                        {kFatigue, values}})) {
    qInfo().noquote() << QStringLiteral("Fatigue study %1 refused: %2").arg(study, logname::text(m_lastError));
    return false;
  }
  // Counted again at once where the static study's results are at hand: the
  // colors in the view follow.
  if (!m_simulationShown.empty() && m_simulationShown.study == study) {
    showFlowStudy(study);
  }
  return true;
}

QString MainWindow::showFatigueResults(const QString& study, const QJsonObject& display) {
  const QString quantity = display.value(QStringLiteral("quantity")).toString(QStringLiteral("life"));
  const QJsonObject field = flowQuery("simulation_field", study, {{QStringLiteral("quantity"), quantity}});
  simulate::ResultsMesh mesh = simulate::ResultsMesh::of(field);
  if (mesh.empty()) {
    return tr("%1 has no results yet: solve it first.").arg(study);
  }
  // The one end that matters is marked: where the life or the safety factor
  // is lowest, where the damage or the stress is highest. None on bodies
  // that are the same all over, as those that never crack.
  const bool lowest = quantity == QLatin1String("life") || quantity == QLatin1String("fatigue_safety_factor");
  const bool same = !(mesh.max > mesh.min);
  mesh.markers.erase(std::remove_if(mesh.markers.begin(), mesh.markers.end(),
                                    [lowest, same](const simulate::ResultsMarker& marker) {
                                      return same || marker.kind != (lowest ? simulate::ResultsMarker::Kind::Lowest
                                                                            : simulate::ResultsMarker::Kind::Highest);
                                    }),
                     mesh.markers.end());
  mesh.showMarkers = true;
  mesh.rigid = true;
  mesh.title = quantityName(quantity);
  mesh.colorScale = simulate::colorScaleOf(str(display, "colors")); // mitcad#6728
  simulate::showInUnits(mesh, simulate::unitsFor(lengthUnit()));
  m_simulationCurrent = mesh.current;
  setSimulationShown(mesh);
  return QString();
}

// ---------------------------------------------------------------------------
// Load Cycles

CommandDef MainWindow::fatigueCyclesCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.fatigue_cycles");
  def.name = tr("Load Cycles");
  def.icon = QStringLiteral("simulate-cycles");
  def.tooltip = tr("Sets how the loads repeat and how many times");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("fatigue"),   QStringLiteral("cycles"),
                  QStringLiteral("repeating"),  QStringLiteral("load case"), QStringLiteral("history"),
                  QStringLiteral("rainflow")};
  const auto is = [](const char* type) { return [type](const CommandState& row) { return rowIs(row, type); }; };
  // A load case is asked for only where there are several, or the row's own
  // is gone.
  const auto asked = [](const QString& input) {
    return [input](const CommandState& row) {
      return loadCaseChoices(row, input).size() > 1 && (input == kLoadCase || rowIs(row, "between"));
    };
  };
  // The study it counts and its load cases, marked when it is a vibration
  // study (mitcad#6852).
  const auto readSource = [this](CommandState& state) {
    QJsonObject curve = flowQuery("simulation_fatigue_curve", simulationStudy());
    curve.insert(QStringLiteral("swings"),
                 str(m_snapshot.simulationStudy(str(curve, "source")), "kind") == QLatin1String("vibration"));
    curve.insert(QStringLiteral("frequency"), fatigueValues(simulationStudy()).value(QStringLiteral("frequency")));
    state.setObject(kCurve, curve);
  };
  // The file chosen in a row, read once the row's own event is over
  // (modelChanged): a note's action takes no part of the panel's values.
  const auto chosen = std::make_shared<QJsonObject>();
  // Reads a row's file: its columns, and the turning points of the column
  // chosen or of the only one.
  const auto read = [this](CommandState& state, int row, const QString& path, const QString& column) {
    QJsonObject history = state.object(rowKey(row, kHistory));
    if (str(history, "path") != path) {
      history = QJsonObject{{QStringLiteral("path"), path}, {QStringLiteral("file"), QFileInfo(path).fileName()}};
    }
    history.remove(QStringLiteral("factors"));
    history.remove(QStringLiteral("problem"));
    history.insert(QStringLiteral("column"), column);
    QJsonObject request{{QStringLiteral("query"), QStringLiteral("simulation_load_history")},
                        {QStringLiteral("path"), path}};
    if (!column.isEmpty()) {
      request.insert(QStringLiteral("column"), column);
    }
    try {
      const QJsonObject answer = queryObject(request);
      history.insert(QStringLiteral("columns"), answer.value(QStringLiteral("columns")));
      history.insert(QStringLiteral("factors"), answer.value(QStringLiteral("factors")).toArray());
      if (column.isEmpty()) {
        history.insert(QStringLiteral("column"), str(answer, "column"));
      }
      qInfo().noquote() << QStringLiteral("Load history of row %1: %2 columns, %3 turning points")
                               .arg(row + 1)
                               .arg(answer.value(QStringLiteral("columns")).toArray().size())
                               .arg(answer.value(QStringLiteral("factors")).toArray().size());
    } catch (const std::exception& e) {
      history.insert(QStringLiteral("problem"), errorText(e));
      qInfo().noquote() << QStringLiteral("Load history of row %1 refused: %2")
                               .arg(row + 1).arg(logname::text(modelText(e)));
    }
    state.setObject(rowKey(row, kHistory), history);
    state.setChoice(rowKey(row, kColumn), str(history, "column"));
  };
  def.inputs = {
      noteInput(QStringLiteral("source"),
                [](const CommandState& state) {
                  InputNote note;
                  const QJsonObject curve = state.object(kCurve);
                  const QString problem = str(curve, "problem");
                  if (problem.isEmpty() && swings(state)) {
                    const QJsonValue frequency = curve.value(QStringLiteral("frequency"));
                    note.text = (frequency.isDouble()
                                     ? tr("The stress of %1 at %2 swings one way and the other.")
                                           .arg(str(curve, "source"), simulate::frequencyText(frequency.toDouble()))
                                     : tr("The largest stress of %1 swings one way and the other.")
                                           .arg(str(curve, "source"))) +
                                QLatin1Char(' ') + tr("An hour at 100 Hz is 360 000 cycles.");
                  } else if (problem.isEmpty()) {
                    note.text = tr("The loads of %1 repeat.").arg(str(curve, "source"));
                  } else {
                    note.notice = modelMessage(problem);
                    note.noticeLevel = NoticeLevel::Error;
                  }
                  return note;
                },
                nullptr),
      listInput(kEvents, tr("Load Cycles"),
                {textInput(QStringLiteral("name"), tr("Name"))
                     .withTooltip(tr("What happens to the part: a start, a landing, a day's use")),
                 choiceInput(kType, tr("Load"),
                             {{QStringLiteral("reversed"), QStringLiteral("Fully Reversed")},
                              {QStringLiteral("zero_to_full"), QStringLiteral("From Zero to Full")},
                              {QStringLiteral("ratio"), QStringLiteral("By a Ratio")},
                              {QStringLiteral("between"), QStringLiteral("Between Two Load Cases")},
                              {QStringLiteral("history"), QStringLiteral("History from a File")}},
                             QStringLiteral("reversed"))
                     .withVisible([](const CommandState& row) { return !swings(row); })
                     .withTooltip(tr("How the load goes in one cycle: one way and the other, on and off, or as told")),
                 choiceInput(kLoadCase, tr("Load Case"), {}, QString())
                     .withChoices([](const CommandState& row) { return loadCaseChoices(row, kLoadCase); })
                     .withVisible(asked(kLoadCase))
                     .withLabel([](const CommandState& row) {
                       return rowIs(row, "between") ? tr("From") : tr("Load Case");
                     })
                     .withTooltip(tr("The static study's load case that repeats, with every load in it")),
                 choiceInput(kOther, tr("To"), {}, QString())
                     .withChoices([](const CommandState& row) { return loadCaseChoices(row, kOther); })
                     .withVisible(asked(kOther))
                     .withTooltip(tr("The load case it goes to and back from")),
                 valueInput(kRatio, tr("Load Ratio"), ValueKind::Unitless, QStringLiteral("0"))
                     .withVisible(is("ratio"))
                     .withTooltip(tr("The lowest load over the highest: -1 is fully reversed, 0 from zero to full")),
                 noteInput(kHistory,
                           [](const CommandState& row) {
                             InputNote note;
                             const QJsonObject history = row.object(kHistory);
                             note.text = historyText(history);
                             note.actions = {tr("Choose File…")};
                             note.notice = str(history, "problem");
                             note.noticeLevel = NoticeLevel::Error;
                             return note;
                           },
                           [this, chosen](int, const CommandState& row, const CommandContext&) {
                             const int index = row.rowIndex();
                             const QString path =
                                 dialogOpenFileName(this, tr("Load History"), dialogFolder(DialogGroup::Import),
                                                    tr("CSV files (*.csv *.txt);;All files (*)"));
                             if (!path.isEmpty()) {
                               rememberDialogFolder(DialogGroup::Import, path);
                               *chosen = QJsonObject{{QStringLiteral("row"), index}, {QStringLiteral("path"), path}};
                             }
                           })
                     .withVisible(is("history")),
                 choiceInput(kColumn, tr("Column"), {}, QString())
                     .withChoices([](const CommandState& row) {
                       Choices choices = {{QString(), QStringLiteral("Choose a column")}};
                       for (const QJsonValue& column :
                            row.object(kHistory).value(QStringLiteral("columns")).toArray()) {
                         choices.append(qMakePair(column.toString(), column.toString()));
                       }
                       return choices;
                     })
                     .withVisible([](const CommandState& row) {
                       return rowIs(row, "history") &&
                              row.object(kHistory).value(QStringLiteral("columns")).toArray().size() > 1;
                     })
                     .withOnChange([read](CommandState& state, const CommandContext&) {
                       for (int row = 0; row < state.rows(kEvents); ++row) {
                         const QJsonObject history = state.object(rowKey(row, kHistory));
                         const QString column = state.choice(rowKey(row, kColumn));
                         if (history.contains(QStringLiteral("path")) && column != str(history, "column")) {
                           read(state, row, str(history, "path"), column);
                         }
                       }
                     })
                     .withTooltip(tr("The file's column that holds the load, as times the load case")),
                 valueInput(kCycles, tr("Cycles"), ValueKind::Unitless, QStringLiteral("1000000"))
                     .withLabel([](const CommandState& row) {
                       return rowIs(row, "history") ? tr("Times") : tr("Cycles");
                     })
                     .withStepMinimum(0.0, true)
                     .withTooltip(tr("How many times it happens in the part's life"))},
                tr("Add Load Cycles"), tr("Load Cycles %1"), 1)
          .withTooltip(tr("What the part has to stand; several rows count as if they took turns")),
      // What the counting takes for granted, where the rows are made.
      noteInput(QStringLiteral("steady"),
                [](const CommandState&) {
                  InputNote note;
                  note.text = tr("All loads of a load case come and go together. If one stays on, such as weight, choose "
                                 "Between Two Load Cases: one with all the loads, one with only those that stay on.");
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) { return !swings(state); }),
  };
  def.enabled = [this] { return str(m_snapshot.simulationStudy(simulationStudy()), "kind") == kFatigue; };
  def.init = [this, chosen, readSource](CommandState& state, const CommandContext&) {
    *chosen = QJsonObject();
    const QString study = simulationStudy();
    readSource(state);
    const QStringList cases = loadCases(state);
    const QJsonArray events = fatigueValues(study).value(kEvents).toArray();
    if (!events.isEmpty()) {
      state.setRows(kEvents, static_cast<int>(events.size()));
    }
    for (int row = 0; row < events.size(); ++row) {
      const QJsonObject event = events.at(row).toObject();
      state.setText(rowKey(row, QStringLiteral("name")), str(event, "name"));
      state.setChoice(rowKey(row, kType), str(event, "type"));
      state.setText(rowKey(row, kCycles), fatigueNumber(event.value(kCycles).toDouble()));
      state.setText(rowKey(row, kRatio), fatigueNumber(event.value(kRatio).toDouble()));
      const auto named = [&cases](const QString& name) {
        return cases.size() == 1 && cases.first() == name ? QString() : name;
      };
      state.setChoice(rowKey(row, kLoadCase), named(str(event, "load_case")));
      state.setChoice(rowKey(row, kOther), named(str(event, "other")));
      if (swings(state)) {
        // The one way a vibration's stress repeats, whatever the rows were
        // for the study counted before.
        state.setChoice(rowKey(row, kType), QStringLiteral("reversed"));
        state.setChoice(rowKey(row, kLoadCase), QString());
      }
      if (event.contains(QStringLiteral("factors"))) {
        state.setObject(rowKey(row, kHistory), {{QStringLiteral("file"), event.value(QStringLiteral("file"))},
                                                {QStringLiteral("factors"), event.value(QStringLiteral("factors"))}});
      }
    }
    qInfo().noquote() << QStringLiteral("Fatigue load cycles panel: %1, %2 load cycles, %3 load cases")
                             .arg(study)
                             .arg(events.size())
                             .arg(cases.size());
  };
  def.modelChanged = [chosen, read, readSource](CommandState& state, const CommandContext&) {
    readSource(state);
    if (!chosen->isEmpty()) {
      const QJsonObject file = *chosen;
      *chosen = QJsonObject();
      const int row = file.value(QStringLiteral("row")).toInt(-1);
      if (row >= 0 && row < state.rows(kEvents)) {
        read(state, row, str(file, "path"), QString());
      }
    }
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    const QString problem = str(state.object(kCurve), "problem");
    if (!problem.isEmpty()) {
      return Built::failure(modelMessage(problem));
    }
    const QStringList cases = loadCases(state);
    for (int i = 0; i < state.rows(kEvents); ++i) {
      const CommandState row = state.row(kEvents, i);
      if (rowIs(row, "between") && cases.size() < 2) {
        return Built::failure(tr("%1 has one load case: a load between two needs another.")
                                  .arg(str(state.object(kCurve), "source")),
                              rowKey(i, kType));
      }
      if (cases.size() > 1 && row.choice(kLoadCase).isEmpty()) {
        return Built::asking(tr("Load Cycles %1: choose the load case.").arg(i + 1), rowKey(i, kLoadCase));
      }
      if (rowIs(row, "between") && (row.choice(kOther).isEmpty() || row.choice(kOther) == row.choice(kLoadCase))) {
        return Built::asking(tr("Load Cycles %1: choose another load case to go to.").arg(i + 1), rowKey(i, kOther));
      }
      if (rowIs(row, "ratio") && !(row.value(kRatio) < 1.0)) {
        return Built::failure(tr("Load Cycles %1: the load ratio must be under 1.").arg(i + 1), rowKey(i, kRatio));
      }
      if (rowIs(row, "history") && row.object(kHistory).value(QStringLiteral("factors")).toArray().isEmpty()) {
        return Built::asking(tr("Load Cycles %1: choose the file with the load's history.").arg(i + 1),
                             rowKey(i, kHistory));
      }
      if (!(row.value(kCycles) > 0.0)) {
        return Built::failure(tr("Load Cycles %1: the number of times must be above 0.").arg(i + 1),
                              rowKey(i, kCycles));
      }
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    QJsonArray events;
    QStringList logged;
    for (int i = 0; i < state.rows(kEvents); ++i) {
      const CommandState row = state.row(kEvents, i);
      const QString type = row.choice(kType);
      QJsonObject event{{QStringLiteral("name"), row.text(QStringLiteral("name")).trimmed()},
                        {kType, type},
                        {kCycles, row.value(kCycles)},
                        {kLoadCase, row.choice(kLoadCase)}};
      if (rowIs(row, "between")) {
        event.insert(kOther, row.choice(kOther));
      } else if (rowIs(row, "ratio")) {
        event.insert(kRatio, row.value(kRatio));
      } else if (rowIs(row, "history")) {
        const QJsonObject history = row.object(kHistory);
        event.insert(QStringLiteral("factors"), history.value(QStringLiteral("factors")));
        event.insert(QStringLiteral("file"), str(history, "file"));
      }
      events.append(event);
      logged << QStringLiteral("%1 %2").arg(type, fatigueNumber(row.value(kCycles)));
    }
    QJsonObject values = fatigueValues(study);
    values.insert(kEvents, events);
    if (!putFatigue(study, values)) {
      return false;
    }
    qInfo().noquote() << QStringLiteral("Fatigue load cycles of %1: %2").arg(study, logged.join(QStringLiteral(", ")));
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Fatigue Settings

CommandDef MainWindow::fatigueSettingsCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.fatigue_settings");
  def.name = tr("Fatigue Settings");
  def.icon = QStringLiteral("simulate-sn-curve");
  def.tooltip = tr("Sets how stress is counted and what weakens the part, and shows its S-N curve");
  def.keywords = {QStringLiteral("simulation"),  QStringLiteral("fatigue"),   QStringLiteral("S-N curve"),
                  QStringLiteral("endurance"),   QStringLiteral("Goodman"),   QStringLiteral("mean stress"),
                  QStringLiteral("surface"),     QStringLiteral("finish"),    QStringLiteral("notch"),
                  QStringLiteral("reliability"), QStringLiteral("criterion"), QStringLiteral("Woehler")};
  // The study's values with the panel's in their place.
  const auto valuesOf = [this](const CommandState& state) {
    QJsonObject values = fatigueValues(simulationStudy());
    for (const char* key : {"criterion", "mean_stress", "finish", "loading"}) {
      values.insert(QLatin1String(key), state.choice(QLatin1String(key)));
    }
    values.insert(QStringLiteral("reliability"), state.choice(QStringLiteral("reliability")).toDouble());
    values.insert(QStringLiteral("notch"),
                  typedNumber(state, QStringLiteral("notch")) ? state.value(QStringLiteral("notch")) : 1.0);
    values.remove(QStringLiteral("diameter"));
    if (typedNumber(state, QStringLiteral("diameter"))) {
      values.insert(QStringLiteral("diameter"), state.value(QStringLiteral("diameter")));
    }
    return values;
  };
  // The curves under those values, asked once for each set of them.
  struct Asked {
    QJsonObject values;
    QJsonObject answer;
    QString problem;
  };
  const auto asked = std::make_shared<Asked>();
  const auto curves = [this, asked, valuesOf](const CommandState& state) -> const Asked& {
    const QJsonObject values = valuesOf(state);
    if (asked->values != values) {
      asked->values = values;
      asked->answer = QJsonObject();
      asked->problem.clear();
      try {
        asked->answer = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_fatigue_curve")},
                                     {QStringLiteral("study"), simulationStudy()},
                                     {kFatigue, values}});
        asked->problem = modelMessage(str(asked->answer, "problem"));
      } catch (const std::exception& e) {
        asked->problem = errorText(e);
      }
    }
    return *asked;
  };
  // The body whose curve is drawn: the chosen one, else the first.
  const auto bodyOf = [](const CommandState& state, const Asked& found) {
    const QJsonArray bodies = found.answer.value(QStringLiteral("bodies")).toArray();
    return bodies.at(state.choice(QStringLiteral("body")).toInt()).toObject();
  };
  def.inputs = {
      choiceInput(QStringLiteral("criterion"), tr("Stress"),
                  {{QStringLiteral("signed_von_mises"), QStringLiteral("Signed Von Mises")},
                   {QStringLiteral("largest_principal"), QStringLiteral("Largest Principal")}},
                  QStringLiteral("signed_von_mises"))
          .withTooltip(
              tr("The stress whose cycles are counted: Von Mises suits ductile metals, the principal brittle ones")),
      choiceInput(QStringLiteral("mean_stress"), tr("Mean Stress"),
                  {{QStringLiteral("goodman"), QStringLiteral("Goodman")},
                   {QStringLiteral("gerber"), QStringLiteral("Gerber")},
                   {QStringLiteral("soderberg"), QStringLiteral("Soderberg")},
                   {QStringLiteral("none"), QStringLiteral("Not Counted")}},
                  QStringLiteral("goodman"))
          .withTooltip(tr("How a steady pull under the cycles shortens the life: Soderberg is the most careful")),
      choiceInput(QStringLiteral("finish"), tr("Surface Finish"),
                  {{QStringLiteral("polished"), QStringLiteral("Polished")},
                   {QStringLiteral("ground"), QStringLiteral("Ground Smooth")},
                   {QStringLiteral("machined"), QStringLiteral("Machined")},
                   {QStringLiteral("hot_rolled"), QStringLiteral("Hot Rolled")},
                   {QStringLiteral("as_forged"), QStringLiteral("As Forged")}},
                  QStringLiteral("machined"))
          .withHeading(tr("The part"))
          .withTooltip(tr("How the surface was made: a crack starts sooner on a rough one")),
      valueInput(QStringLiteral("diameter"), tr("Section Diameter"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return tr("not counted"); })
          .withTooltip(tr("The diameter of a bent or twisted section, for the size's effect; empty: not counted")),
      choiceInput(QStringLiteral("loading"), tr("Kind of Loading"),
                  {{QStringLiteral("bending"), QStringLiteral("Bending")},
                   {QStringLiteral("axial"), QStringLiteral("Pull and Push")},
                   {QStringLiteral("torsion"), QStringLiteral("Twisting")}},
                  QStringLiteral("axial"))
          .withTooltipFor([this](const CommandState&) {
            const simulate::QuantityUnit unit = simulate::unitsFor(lengthUnit()).length;
            //: %1 a thickness with its unit ("34 mm").
            return tr("What the loads mostly do to the part; over %1 thick a bent section is the weaker one")
                .arg(simulate::withUnit(simulate::threeDigits(simulate::toShown(34.0, unit)), unit.name));
          })
          .withTooltip(tr("What the loads mostly do to the part")),
      choiceInput(QStringLiteral("reliability"), tr("Reliability"),
                  {{QStringLiteral("50"), QStringLiteral("50\u00a0%")},
                   {QStringLiteral("90"), QStringLiteral("90\u00a0%")},
                   {QStringLiteral("95"), QStringLiteral("95\u00a0%")},
                   {QStringLiteral("99"), QStringLiteral("99\u00a0%")},
                   {QStringLiteral("99.9"), QStringLiteral("99.9\u00a0%")},
                   {QStringLiteral("99.99"), QStringLiteral("99.99\u00a0%")}},
                  QStringLiteral("99"))
          .withTooltip(tr("How many parts of a hundred stand the endurance limit; short lives are less sure")),
      valueInput(QStringLiteral("notch"), tr("Notch Factor"), ValueKind::Unitless, QStringLiteral("1"))
          .withStepMinimum(1.0)
          .withTooltip(tr("The fatigue notch factor of a groove or a thread that is not modeled; 1: none")),
      choiceInput(QStringLiteral("body"), tr("Body"), {}, QStringLiteral("0"))
          .withChoices([curves](const CommandState& state) {
            Choices choices;
            const QJsonArray bodies = curves(state).answer.value(QStringLiteral("bodies")).toArray();
            for (int i = 0; i < bodies.size(); ++i) {
              choices.append(qMakePair(QString::number(i), str(bodies.at(i).toObject(), "name")));
            }
            return choices;
          })
          .withVisible([curves](const CommandState& state) {
            return curves(state).answer.value(QStringLiteral("bodies")).toArray().size() > 1;
          })
          .withHeading(tr("S-N curve"))
          .withTooltip(tr("The body whose curve is drawn")),
      noteInput(QStringLiteral("factors"),
                [this, curves, bodyOf](const CommandState& state) {
                  InputNote note;
                  const Asked& found = curves(state);
                  const QJsonObject body = bodyOf(state, found);
                  const QJsonObject curve = body.value(kCurve).toObject();
                  if (curve.isEmpty()) {
                    note.notice = found.problem.isEmpty() ? modelMessage(str(body, "problem")) : found.problem;
                    note.noticeLevel = NoticeLevel::Error;
                    return note;
                  }
                  const simulate::Units units = simulate::unitsFor(lengthUnit());
                  note.text = tr("%1: stress amplitude against cycles.").arg(str(curve, "material"));
                  if (curve.value(QStringLiteral("estimated")).toBool()) {
                    note.notice =
                        tr("Estimated from the tensile strength: a measured curve in the material is better.");
                    note.noticeLevel = NoticeLevel::Warning;
                  }
                  note.table = simulate::factorTable(curve, units);
                  note.chart = simulate::snChart(curve, QJsonArray(), units);
                  return note;
                },
                nullptr),
  };
  def.enabled = [this] { return str(m_snapshot.simulationStudy(simulationStudy()), "kind") == kFatigue; };
  def.init = [this, asked](CommandState& state, const CommandContext&) {
    *asked = Asked();
    const QString study = simulationStudy();
    const QJsonObject values = fatigueValues(study);
    for (const char* key : {"criterion", "mean_stress", "finish", "loading"}) {
      if (values.contains(QLatin1String(key))) {
        state.setChoice(QLatin1String(key), str(values, key));
      }
    }
    if (values.contains(QStringLiteral("reliability"))) {
      state.setChoice(QStringLiteral("reliability"),
                      QString::number(values.value(QStringLiteral("reliability")).toDouble(), 'g', 6));
    }
    if (values.contains(QStringLiteral("notch"))) {
      state.setText(QStringLiteral("notch"), fatigueNumber(values.value(QStringLiteral("notch")).toDouble()));
    }
    if (values.value(QStringLiteral("diameter")).isDouble()) {
      const simulate::QuantityUnit unit = simulate::unitsFor(lengthUnit()).length;
      state.setText(QStringLiteral("diameter"),
                    QStringLiteral("%1 %2").arg(
                        fatigueNumber(simulate::toShown(values.value(QStringLiteral("diameter")).toDouble(), unit)),
                        unit.name));
    }
    qInfo().noquote() << QStringLiteral("Fatigue settings panel: %1").arg(study);
  };
  // A material or a load case may have changed.
  def.modelChanged = [asked](CommandState&, const CommandContext&) { *asked = Asked(); };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (typedNumber(state, QStringLiteral("notch")) && state.value(QStringLiteral("notch")) < 1.0) {
      return Built::failure(tr("The notch factor is 1 for no notch, or more."), QStringLiteral("notch"));
    }
    if (typedNumber(state, QStringLiteral("diameter")) && !(state.value(QStringLiteral("diameter")) > 0.0)) {
      return Built::failure(tr("The section's diameter must be above 0, or left empty."), QStringLiteral("diameter"));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this, valuesOf](const CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    const QJsonObject values = valuesOf(state);
    if (!putFatigue(study, values)) {
      return false;
    }
    QJsonObject logged = values;
    logged.remove(kEvents);
    qInfo().noquote()
        << QStringLiteral("Fatigue settings of %1: %2").arg(study, QString::fromUtf8(compactJson(logged)));
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Fatigue Results

CommandDef MainWindow::fatigueResultsCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.fatigue_results");
  def.name = tr("Fatigue Results");
  def.icon = QStringLiteral("simulate-results");
  def.tooltip = tr("Shows where and after how many cycles the part cracks");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("fatigue"), QStringLiteral("results"),
                  QStringLiteral("life"),       QStringLiteral("damage"),  QStringLiteral("crack"),
                  QStringLiteral("cycles"),     QStringLiteral("safety factor")};
  const auto results = [](const CommandState& state) { return state.object(QStringLiteral("results")); };
  const auto bodies = [results](const CommandState& state) {
    return results(state).value(QStringLiteral("bodies")).toArray();
  };
  const auto outOfDate = [results](const CommandState& state) {
    const QJsonObject answer = results(state);
    return answer.value(QStringLiteral("solved")).toBool() && !answer.value(QStringLiteral("current")).toBool();
  };
  def.inputs = {
      choiceInput(QStringLiteral("quantity"), tr("Quantity"), fatigueQuantities(), QStringLiteral("life"))
          .withTooltip(tr("What the bodies' colors show")),
      simulationColorScaleInput(),
      noteInput(QStringLiteral("stale"),
                [this](const CommandState&) {
                  InputNote note;
                  const bool solving = m_simulationSolve && m_simulationSolveStudy == simulationStudy();
                  const QString source = str(fatigueValues(simulationStudy()), "study");
                  const bool swinging =
                      str(m_snapshot.simulationStudy(source), "kind") == QLatin1String("vibration");
                  note.notice = solving ? tr("The design changed: solving it again.")
                                 : swinging
                                     ? tr("The design or the vibration study changed since these results were solved.")
                                     : tr("The design or the static study changed since these results were solved.");
                  note.noticeLevel = solving ? NoticeLevel::Information : NoticeLevel::Warning;
                  if (!solving) {
                    note.actions = {tr("Solve")};
                  }
                  return note;
                },
                [this](int, const CommandState&, const CommandContext&) {
                  runSimulationAction(QStringLiteral("solve"), simulationStudy());
                })
          .withVisible(outOfDate),
      noteInput(QStringLiteral("verdict"),
                [results, bodies](const CommandState& state) {
                  InputNote note;
                  const QString verdict = modelMessage(str(results(state), "verdict"));
                  if (verdict.isEmpty()) {
                    return note;
                  }
                  const QJsonArray all = bodies(state);
                  const int worst = results(state).value(QStringLiteral("worst_body")).toInt();
                  note.text = all.size() > 1 ? tr("%1: %2.").arg(str(all.at(worst).toObject(), "name"), verdict)
                                             : tr("%1.").arg(verdict);
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("warnings"),
                [results](const CommandState& state) {
                  InputNote note;
                  note.notice = messageLines(results(state).value(QStringLiteral("warnings"))).join(QLatin1Char('\n'));
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr),
      choiceInput(QStringLiteral("body"), tr("Body"), {}, QString())
          .withChoices([bodies](const CommandState& state) {
            Choices choices;
            const QJsonArray all = bodies(state);
            for (int i = 0; i < all.size(); ++i) {
              choices.append(qMakePair(QString::number(i), str(all.at(i).toObject(), "name")));
            }
            return choices;
          })
          .withVisible([bodies](const CommandState& state) { return bodies(state).size() > 1; })
          .withTooltip(tr("The body whose numbers and curve are shown")),
      noteInput(QStringLiteral("numbers"),
                [this](const CommandState& state) {
                  InputNote note;
                  note.table = simulate::fatigueNumbers(shownBody(state), simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("curve"),
                [this](const CommandState& state) {
                  InputNote note;
                  const QJsonObject body = shownBody(state);
                  const QJsonObject curve = body.value(kCurve).toObject();
                  note.chart = simulate::snChart(curve, body.value(kEvents).toArray(),
                                                 simulate::unitsFor(lengthUnit()));
                  if (!note.chart.isEmpty()) {
                    note.text = curve.value(QStringLiteral("estimated")).toBool()
                                    ? tr("Estimated from the tensile strength. The rings are the load cycles.")
                                    : tr("The material's own curve. The rings are the load cycles.");
                  }
                  return note;
                },
                nullptr)
          .withHeading(tr("S-N curve")),
      noteInput(QStringLiteral("events"),
                [this](const CommandState& state) {
                  InputNote note;
                  note.table = simulate::eventTable(shownBody(state), simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr)
          .withHeading(tr("Load cycles where it cracks first")),
      noteInput(QStringLiteral("limits"),
                [results](const CommandState& state) {
                  InputNote note;
                  note.text = messageLines(results(state).value(QStringLiteral("limits"))).join(QLatin1Char('\n'));
                  return note;
                },
                nullptr)
          .withHeading(tr("What the life leaves out")),
  };
  const auto fill = [this](CommandState& state, bool opening) {
    const QString study = simulationStudy();
    // Worked out from the static study's results in the session or in the
    // results folder where those are at hand.
    const QJsonObject answer =
        flowQuery("simulation_results", study, {{QStringLiteral("cache"), simulationCacheFolder()}});
    state.setObject(QStringLiteral("results"), answer);
    if (opening) {
      const QJsonObject shown = m_simulationDisplays.value(study).value(QStringLiteral("flow")).toObject();
      state.setChoice(QStringLiteral("colors"),
                      simulate::colorScaleKey(simulate::colorScaleOf(str(shown, "colors"))));
      const QString last = str(shown, "quantity");
      if (!last.isEmpty()) {
        state.setChoice(QStringLiteral("quantity"), last);
      }
      state.setChoice(QStringLiteral("body"),
                      QString::number(answer.value(QStringLiteral("worst_body")).toInt()));
    }
    const bool solved = answer.value(QStringLiteral("solved")).toBool();
    qInfo().noquote() << QStringLiteral("Simulation results panel: %1, %2")
                             .arg(study, !solved ? QStringLiteral("not solved")
                                         : answer.value(QStringLiteral("current")).toBool()
                                             ? QStringLiteral("solved")
                                             : QStringLiteral("out of date"));
    if (solved) {
      qInfo().noquote() << QStringLiteral("Fatigue verdict of %1: %2").arg(study, str(answer, "verdict"));
    }
  };
  def.init = [fill](CommandState& state, const CommandContext&) { fill(state, true); };
  def.modelChanged = [fill](CommandState& state, const CommandContext&) { fill(state, false); };
  def.build = [this, results](const CommandState& state, const CommandContext&) -> Built {
    if (!results(state).value(QStringLiteral("solved")).toBool()) {
      return Built::failure(tr("%1 has no results yet: solve it first.").arg(simulationStudy()));
    }
    return Built::of(QJsonObject{
        {QStringLiteral("study"), simulationStudy()},
        {QStringLiteral("flow"),
         QJsonObject{{QStringLiteral("quantity"), state.choice(QStringLiteral("quantity"))},
                     {QStringLiteral("colors"), state.choice(QStringLiteral("colors"))}}}});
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
    // What the study's eye and its tab show again.
    m_simulationDisplays.insert(study, field);
    return showFatigueResults(study, field.value(QStringLiteral("flow")).toObject());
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

} // namespace mitcad
