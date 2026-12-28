// SPDX-License-Identifier: MIT
// Beams and shells in the Simulate workspace (mitcad#3280; app/COMMANDS.md "The
// Simulate workspace: beams and shells"; core/model-api/src/reference/simulation.md
// "Simulation studies: beams, shells and mixed models"): the Beam or Shell
// panel models the picked bodies of a static study as beams (along their
// long axis, pinned ends or not, their elements) or shells (on their
// mid-surface, of a thickness), or as solids again. Its OK is one
// edit_simulation_study with the study's idealisations.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"

#include <cmath>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QtLogging>

namespace mitcad {
namespace {

const QString kBeam = QStringLiteral("beam");
const QString kShell = QStringLiteral("shell");
const QString kSolid = QStringLiteral("solid");

bool asBeam(const CommandState& state) { return state.choice(QStringLiteral("as")) == kBeam; }

bool asShell(const CommandState& state) { return state.choice(QStringLiteral("as")) == kShell; }

// A thickness typed; none is a sheet metal body's own (mitcad#4809).
bool thicknessTyped(const CommandState& state) { return !state.text(QStringLiteral("thickness")).trimmed().isEmpty(); }

// The ways of modelling a body, given in English to the panel, which
// translates them in the "Choice" context. Shell is translated where it is
// given, with its disambiguation: "Shell" alone is the Shell feature's.
[[maybe_unused]] const char* const kIdealisationChoiceLabels[] = {QT_TRANSLATE_NOOP("Choice", "Beam"),
                                                                  QT_TRANSLATE_NOOP("Choice", "Solid")};

} // namespace

void MainWindow::registerSimulateBeamCommands() { m_registry->add(simulationIdealisationCommand()); }

CommandDef MainWindow::simulationIdealisationCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.idealise");
  def.name = tr("Beam or Shell");
  def.icon = QStringLiteral("build-joint-butt");
  def.tooltip = tr("Models bodies of a static study as beams or shells instead of solids");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("beam"), QStringLiteral("shell"),
                  QStringLiteral("frame"), QStringLiteral("profile"), QStringLiteral("sheet"),
                  QStringLiteral("plate"), QStringLiteral("thin")};
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), tr("Bodies"), SelectKind::Body, 0, 0)
          .withTooltip(tr("The study's bodies to model this way")),
      choiceInput(QStringLiteral("as"), tr("Model As"),
                  {{kBeam, QStringLiteral("Beam")}, {kShell, QStringLiteral("Shell")}, {kSolid, QStringLiteral("Solid")}},
                  kBeam)
          .withTooltip(tr("A beam along the body's length, a shell on its mid-surface, or a solid"))
          .withChoices([](const CommandState&) {
            // Shell disambiguated: "Shell" alone is the Shell feature's.
            // Translated here in the context the panel looks labels up in
            // (mitcad#2737), with the disambiguation it cannot give.
            return QVector<QPair<QString, QString>>{
                {kBeam, QStringLiteral("Beam")},
                {kShell, QCoreApplication::translate("Choice", "Shell", "Simulation: a body modelled as a shell")},
                {kSolid, QStringLiteral("Solid")}};
          }),
      checkInput(QStringLiteral("pinned"), tr("Pinned Ends"))
          .withTooltip(tr("The beam's ends turn freely; an end at a BUILD joint is rigid or pinned as its joint is"))
          .withVisible(asBeam),
      valueInput(QStringLiteral("elements"), tr("Elements"), ValueKind::Unitless, QStringLiteral("10"))
          .withTooltip(tr("The elements along the beam, 1 to 100"))
          .withVisible(asBeam),
      // Empty on a sheet metal body: its Sheet Rules' thickness
      // (mitcad#4809).
      valueInput(QStringLiteral("thickness"), tr("Thickness"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Sheet metal's"); })
          .withTooltip(tr("The shell's thickness; empty: a sheet metal body's own"))
          .withVisible(asShell),
  };
  // A beam's or a shell's Browser row (mitcad#4809): the panel on that
  // body as it is modelled.
  def.load = [](const QJsonObject& entry, CommandState& state, const CommandContext&) {
    Selection body;
    body.append(SelectionItem{SelectKind::Body, str(entry, "body"), QString(), QString()});
    state.setItems(QStringLiteral("bodies"), body);
    const QString as = str(entry, "as");
    state.setChoice(QStringLiteral("as"), as == kShell ? kShell : kBeam);
    if (as == kShell) {
      const double thickness = entry.value(QStringLiteral("thickness")).toDouble();
      state.setText(QStringLiteral("thickness"),
                    thickness > 0.0 ? QStringLiteral("%1 mm").arg(QString::number(thickness, 'g', 6)) : QString());
    } else {
      state.setChecked(QStringLiteral("pinned"), entry.value(QStringLiteral("pinned")).toBool());
      if (entry.contains(QStringLiteral("elements"))) {
        state.setText(QStringLiteral("elements"),
                      QString::number(entry.value(QStringLiteral("elements")).toInt()));
      }
    }
  };
  def.enabled = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (state.items(QStringLiteral("bodies")).isEmpty()) {
      return Built::failure(MainWindow::tr("Pick the bodies."), QStringLiteral("bodies"));
    }
    if (asBeam(state)) {
      const double elements = state.value(QStringLiteral("elements"));
      if (!(elements >= 1.0 && elements <= 100.0) || std::floor(elements) != elements) {
        return Built::failure(MainWindow::tr("Give 1 to 100 elements."), QStringLiteral("elements"));
      }
    }
    // Empty: the sheet metal's own thickness; a body that is no sheet
    // metal then stays solid, and the solve says why in words.
    if (asShell(state) && thicknessTyped(state) && !(state.value(QStringLiteral("thickness")) > 0.0)) {
      return Built::failure(MainWindow::tr("Give the shell's thickness, or leave it empty on a sheet metal body."),
                            QStringLiteral("thickness"));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    const QJsonObject current = m_snapshot.simulationStudy(study);
    if (current.isEmpty()) {
      showHint(tr("Add a study first: New Study in the Simulate workspace."));
      return false;
    }
    QStringList bodies;
    for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
      if (!bodies.contains(item.owner)) {
        bodies << item.owner;
      }
    }
    // The study's idealisations without the picked bodies', then theirs.
    QJsonArray idealisations;
    for (const QJsonValue& value : current.value(QStringLiteral("idealisations")).toArray()) {
      if (!bodies.contains(str(value.toObject(), "body"))) {
        idealisations.append(value);
      }
    }
    const QString as = state.choice(QStringLiteral("as"));
    if (as != kSolid) {
      for (const QString& body : bodies) {
        QJsonObject idealisation{{QStringLiteral("body"), body}, {QStringLiteral("as"), as}};
        if (as == kBeam) {
          if (state.checked(QStringLiteral("pinned"))) {
            idealisation.insert(QStringLiteral("pinned"), true);
          }
          idealisation.insert(QStringLiteral("elements"),
                              static_cast<int>(std::lround(state.value(QStringLiteral("elements")))));
        } else if (thicknessTyped(state)) {
          // Lengths are evaluated in mm already; none: the sheet metal's.
          idealisation.insert(QStringLiteral("thickness"), state.value(QStringLiteral("thickness")));
        }
        idealisations.append(idealisation);
      }
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                              {QStringLiteral("name"), study},
                              {QStringLiteral("idealisations"), idealisations}};
    if (!runModelCommand(command)) {
      qInfo().noquote() << QStringLiteral("Simulation beams and shells refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    setSimulationStudy(study);
    qInfo().noquote() << QStringLiteral("Simulation bodies of %1 as %2: %3").arg(study, as, bodies.join(QStringLiteral(", ")));
    return true;
  };
  return def;
}

void MainWindow::runSimulationMemberAction(const QString& action, const QJsonObject& study, const QString& body) {
  const QString name = str(study, "name");
  QJsonObject entry;
  QJsonArray kept;
  for (const QJsonValue& value : study.value(QStringLiteral("idealisations")).toArray()) {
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
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                              {QStringLiteral("name"), name},
                              {QStringLiteral("idealisations"), kept}};
    if (runModelCommand(command)) {
      qInfo().noquote() << QStringLiteral("Simulation bodies of %1 as solid: %2").arg(name, body);
    }
    return;
  }
  if (action == QStringLiteral("edit")) {
    if (const CommandDef* def = m_registry->find(QStringLiteral("simulate.idealise"))) {
      startFeatureCommand(*def, QString(), entry);
    }
  }
}

} // namespace mitcad
