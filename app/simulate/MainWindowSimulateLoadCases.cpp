// SPDX-License-Identifier: MIT
// Load Cases in the Simulate workspace (mitcad#6149; app/COMMANDS.md "The
// Simulate workspace: load cases, forces by geometry, reactions and the mesh
// before the solve"): a panel with the study's cases, one shown at a time
// with its name and, for each of the study's loads, whether the case has it
// and its factor; and the Load Case choice of a new load's panel, so that a
// load added while there are cases is never left out silently. OK writes all
// the cases in one edit_simulation_study.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"
#include "LoadCases.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QLocale>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

const QString kCase = QStringLiteral("load_case");
const QString kName = QStringLiteral("name");
const QString kLoads = QStringLiteral("loads");
const QString kActs = QStringLiteral("acts");
const QString kFactor = QStringLiteral("factor");
// The panel's working copy: {"study", "loads": [names], "cases": [{"name",
// "loads": [{"acts", "factor", "text"}, ...]}], "shown": index}, the loads
// of a case in the study's order.
const QString kWork = QStringLiteral("cases");

QString actsKey(int row) { return CommandState::rowKey(kLoads, row, kActs); }
QString factorKey(int row) { return CommandState::rowKey(kLoads, row, kFactor); }

QJsonArray casesOf(const CommandState& state) { return state.object(kWork).value(QStringLiteral("cases")).toArray(); }

int shownCase(const CommandState& state) { return state.object(kWork).value(QStringLiteral("shown")).toInt(-1); }

bool anyCase(const CommandState& state) { return !casesOf(state).isEmpty(); }

// The case the inputs show, as they are now.
QJsonObject typedCase(const CommandState& state) {
  QJsonArray loads;
  for (int row = 0; row < state.rows(kLoads); ++row) {
    QJsonObject load{{QStringLiteral("acts"), state.checked(actsKey(row))},
                     {QStringLiteral("text"), state.text(factorKey(row))}};
    const double factor = state.value(factorKey(row));
    if (std::isfinite(factor)) {
      load.insert(QStringLiteral("factor"), factor);
    }
    loads.append(load);
  }
  return {{QStringLiteral("name"), state.text(kName).trimmed()}, {QStringLiteral("loads"), loads}};
}

// The cases with what the inputs show in place of the shown one.
QJsonArray typedCases(const CommandState& state) {
  QJsonArray cases = casesOf(state);
  const int shown = shownCase(state);
  if (shown >= 0 && shown < cases.size()) {
    cases[shown] = typedCase(state);
  }
  return cases;
}

// The case at `index` in the inputs; none: they are hidden.
void showCase(CommandState& state, const QJsonArray& cases, int index) {
  QJsonObject work = state.object(kWork);
  work.insert(QStringLiteral("cases"), cases);
  work.insert(QStringLiteral("shown"), index);
  state.setObject(kWork, work);
  state.setChoice(kCase, index < 0 ? QString() : QString::number(index));
  const QJsonObject shown = index < 0 ? QJsonObject() : cases.at(index).toObject();
  state.setText(kName, str(shown, "name"));
  const QJsonArray loads = shown.value(QStringLiteral("loads")).toArray();
  state.setRows(kLoads, static_cast<int>(loads.size()));
  for (int row = 0; row < loads.size(); ++row) {
    const QJsonObject load = loads.at(row).toObject();
    state.setChecked(actsKey(row), load.value(QStringLiteral("acts")).toBool());
    state.setText(factorKey(row), str(load, "text"));
    const QJsonValue factor = load.value(QStringLiteral("factor"));
    if (factor.isDouble()) {
      state.setValue(factorKey(row), factor.toDouble());
    }
  }
}

// A new case with every load of the study.
QJsonObject newCase(const CommandState& state, const QJsonArray& cases) {
  QStringList taken;
  for (const QJsonValue& value : cases) {
    taken << str(value.toObject(), "name");
  }
  QString name;
  for (int n = 1; name.isEmpty() || taken.contains(name); ++n) {
    name = MainWindow::tr("Case %1").arg(n);
  }
  QJsonArray loads;
  for (qsizetype i = 0; i < state.object(kWork).value(QStringLiteral("loads")).toArray().size(); ++i) {
    loads.append(QJsonObject{{QStringLiteral("acts"), true},
                             {QStringLiteral("factor"), 1.0},
                             {QStringLiteral("text"), QStringLiteral("1")}});
  }
  return {{QStringLiteral("name"), name}, {QStringLiteral("loads"), loads}};
}

// The working copy as the model keeps it.
QJsonArray modelCases(const CommandState& state, const QJsonArray& cases) {
  const QJsonArray names = state.object(kWork).value(QStringLiteral("loads")).toArray();
  QJsonArray out;
  for (const QJsonValue& value : cases) {
    QJsonArray loads;
    const QJsonArray rows = value.toObject().value(QStringLiteral("loads")).toArray();
    for (int i = 0; i < rows.size(); ++i) {
      const QJsonObject row = rows.at(i).toObject();
      if (row.value(QStringLiteral("acts")).toBool()) {
        loads.append(QJsonArray{names.at(i), row.value(QStringLiteral("factor")).toDouble(1.0)});
      }
    }
    out.append(QJsonObject{{QStringLiteral("name"), str(value.toObject(), "name")}, {QStringLiteral("loads"), loads}});
  }
  return out;
}

} // namespace

InputDef MainWindow::simulationLoadCaseInput() {
  const auto cases = [this] {
    return m_snapshot.simulationStudy(simulationStudy()).value(QStringLiteral("load_cases")).toArray();
  };
  return choiceInput(kCase, tr("Load Case"), {}, simulate::everyLoadCase())
      .withChoices([cases](const CommandState&) {
        Choices choices = {
            {simulate::everyLoadCase(), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "All load cases"))}};
        for (const QJsonValue& value : cases()) {
          const QString name = str(value.toObject(), "name");
          choices.append(qMakePair(simulate::oneLoadCase(name), name));
        }
        return choices;
      })
      .withVisible([cases](const CommandState& state) {
        return state.object(QStringLiteral("edited")).isEmpty() && !cases().isEmpty();
      })
      .withTooltip(tr("The load cases the new load acts in; Load Cases sets its factor in each"));
}

void MainWindow::registerSimulateLoadCaseCommands() { m_registry->add(simulationLoadCasesCommand()); }

CommandDef MainWindow::simulationLoadCasesCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.load_cases");
  def.name = tr("Load Cases");
  def.icon = QStringLiteral("simulate-load-cases");
  def.tooltip = tr("Groups the study's loads with factors: each load case has its own results");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("load"), QStringLiteral("case"),
                  QStringLiteral("combination"), QStringLiteral("factor")};
  def.editedKind = QStringLiteral("simulation load cases");
  def.inputs = {
      noteInput(QStringLiteral("cases_note"),
                [](const CommandState& state) {
                  InputNote note;
                  if (!anyCase(state)) {
                    note.text = tr("No load cases: every load acts together.");
                  }
                  note.actions << tr("New Load Case");
                  if (anyCase(state)) {
                    note.actions << tr("Remove Load Case");
                  }
                  return note;
                },
                nullptr)
          .withNoteEdit([](int action, CommandState& state, const CommandContext&) {
            QJsonArray cases = typedCases(state);
            if (action == 0) {
              cases.append(newCase(state, cases));
              showCase(state, cases, static_cast<int>(cases.size()) - 1);
              qInfo().noquote() << QStringLiteral("Load case added in the panel: %1")
                                       .arg(str(cases.last().toObject(), "name"));
              return;
            }
            const int shown = shownCase(state);
            if (shown < 0 || shown >= cases.size()) {
              return;
            }
            qInfo().noquote() << QStringLiteral("Load case removed in the panel: %1")
                                     .arg(str(cases.at(shown).toObject(), "name"));
            cases.removeAt(shown);
            showCase(state, cases, std::min(shown, static_cast<int>(cases.size()) - 1));
          })
          .withTooltip(tr("A new case starts with every load at the factor 1")),
      choiceInput(kCase, tr("Load Case"), {}, QString())
          .withChoices([](const CommandState& state) {
            Choices choices;
            const QJsonArray cases = typedCases(state);
            for (int i = 0; i < cases.size(); ++i) {
              choices.append(qMakePair(QString::number(i), str(cases.at(i).toObject(), "name")));
            }
            return choices;
          })
          .withOnChange([](CommandState& state, const CommandContext&) {
            bool ok = false;
            const int chosen = state.choice(kCase).toInt(&ok);
            const QJsonArray cases = typedCases(state);
            if (ok && chosen >= 0 && chosen < cases.size() && chosen != shownCase(state)) {
              showCase(state, cases, chosen);
              qInfo().noquote() << QStringLiteral("Load case shown in the panel: %1")
                                       .arg(str(cases.at(chosen).toObject(), "name"));
            }
          })
          .withVisible(anyCase)
          .withTooltip(tr("The load case whose loads are shown")),
      textInput(kName, tr("Name")).withVisible(anyCase).withTooltip(tr("What the results call the load case")),
      listInput(kLoads, tr("Loads"),
                {checkInput(kActs, tr("In the load case"))
                     .withLabel([](const CommandState& row) {
                       return row.whole()
                           .object(kWork)
                           .value(QStringLiteral("loads"))
                           .toArray()
                           .at(row.rowIndex())
                           .toString();
                     })
                     .withTooltip(tr("Whether the load acts in the load case")),
                 valueInput(kFactor, tr("Factor"), ValueKind::Unitless, QStringLiteral("1"))
                     .withVisible([](const CommandState& row) { return row.checked(kActs); })
                     .withoutMakeDefault()
                     .withTooltip(tr("Multiplies the load's force; for 20\u00a0% more speed of a rotation, type 1.44"))},
                QString(), QString(), 0)
          .withRowsOnOneLine(QString())
          .withFixedRows()
          .withVisible(anyCase)
          .withTooltip(tr("The study's loads: on in the load case with a factor, or left out")),
  };
  def.enabled = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  const auto fill = [this](const QString& study, const QString& chosen, CommandState& state) {
    const QJsonObject current = m_snapshot.simulationStudy(study);
    QJsonArray names;
    for (const QJsonValue& value : current.value(QStringLiteral("loads")).toArray()) {
      // A point mass is in every case (mitcad#6151).
      if (simulate::inLoadCases(value.toObject())) {
        names.append(str(value.toObject(), "name"));
      }
    }
    QJsonArray cases;
    int shown = 0;
    for (const QJsonValue& value : current.value(QStringLiteral("load_cases")).toArray()) {
      const QJsonObject entry = value.toObject();
      if (str(entry, "name") == chosen) {
        shown = static_cast<int>(cases.size());
      }
      QJsonArray loads;
      for (const QJsonValue& name : std::as_const(names)) {
        bool acts = false;
        double factor = 1.0;
        for (const QJsonValue& of : entry.value(QStringLiteral("loads")).toArray()) {
          if (of.toArray().at(0) == name) {
            acts = true;
            factor = of.toArray().at(1).toDouble(1.0);
          }
        }
        loads.append(QJsonObject{{QStringLiteral("acts"), acts},
                                 {QStringLiteral("factor"), factor},
                                 {QStringLiteral("text"), simulate::factorText(factor)}});
      }
      cases.append(QJsonObject{{QStringLiteral("name"), str(entry, "name")}, {QStringLiteral("loads"), loads}});
    }
    state.setObject(kWork, {{QStringLiteral("study"), study}, {QStringLiteral("loads"), names}});
    showCase(state, cases, cases.isEmpty() ? -1 : shown);
    qInfo().noquote() << QStringLiteral("Load cases panel: %1, %2 load(s), %3 case(s)")
                             .arg(study)
                             .arg(names.size())
                             .arg(cases.size());
  };
  def.init = [this, fill](CommandState& state, const CommandContext&) {
    if (state.object(kWork).isEmpty()) {
      fill(simulationStudy(), QString(), state);
    }
  };
  // A case's row in the Browser: the panel on that case.
  def.load = [fill](const QJsonObject& entry, CommandState& state, const CommandContext&) {
    fill(str(entry, "study"), str(entry, "name"), state);
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    QStringList names;
    for (const QJsonValue& value : typedCases(state)) {
      const QJsonObject entry = value.toObject();
      const QString name = str(entry, "name");
      if (name.isEmpty()) {
        return Built::failure(tr("Give every load case a name."), kName);
      }
      if (names.contains(name)) {
        return Built::failure(tr("Two load cases have the same name."), kName);
      }
      names << name;
      for (const QJsonValue& load : entry.value(QStringLiteral("loads")).toArray()) {
        const QJsonObject row = load.toObject();
        if (row.value(QStringLiteral("acts")).toBool() && !row.value(QStringLiteral("factor")).isDouble()) {
          return Built::failure(tr("Give every load of a load case its factor."), kLoads);
        }
      }
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QString study = str(state.object(kWork), "study");
    const QJsonArray cases = modelCases(state, typedCases(state));
    if (cases == m_snapshot.simulationStudy(study).value(QStringLiteral("load_cases")).toArray()) {
      return true; // nothing changed: no undo step
    }
    if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                          {QStringLiteral("name"), study},
                          {QStringLiteral("load_cases"), cases}})) {
      qInfo().noquote() << QStringLiteral("Simulation load cases refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    QStringList logged;
    for (const QJsonValue& value : cases) {
      logged << QStringLiteral("%1 [%2]").arg(str(value.toObject(), "name"),
                                              simulate::loadCaseLoads(value.toObject()));
    }
    qInfo().noquote() << QStringLiteral("Simulation load cases of %1: %2")
                             .arg(study, logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral("; ")));
    return true;
  };
  return def;
}

} // namespace mitcad
