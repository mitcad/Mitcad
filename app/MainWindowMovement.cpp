// SPDX-License-Identifier: MIT
// Movement levels of components in the main window (mitcad#5279, GitHub
// mitcad/Mitcad#1701; app/COMMANDS.md "Mode: Play, Joints and Full";
// motion/MovementLevels.hpp for the levels and their ceiling).
//
// - The Assemble group's Mode button (`assemble.mode`, on the Solid and
//   Assembly tabs) opens a menu of the three levels, Play, Joints and Full
//   (`assemble.mode_play`, `assemble.mode_joints`, `assemble.mode_full`),
//   the window's checked; a level its ceiling keeps out is disabled, its
//   tooltip saying why. In a read-only window Joints and Full stay enabled:
//   choosing one says that editing must start first (the read-only band's
//   Edit, Take Over and Request Edit Access…) and the window takes it once
//   editing starts. Cycle Mode (`assemble.mode_cycle`) goes on to the next
//   allowed level; it ships without a key.
// - The window's level is session state (not saved, no undo step), given to
//   the model (`set_movement_level`), which refuses kept moves beyond it as
//   beyond a design policy's `movement`. Play keeps no change: the command
//   gates refuse what changes the design as in a read-only window
//   (keepsNoChange), the reason naming the Mode. Joints refuses posing
//   (Pose Component…, `pose_occurrence`, `pose_by_move`).
// - The project indicator shows "Mode: Play" or "Mode: Joints" after the
//   edit lock's state (nothing at Full), in the Docked and the Floating
//   layout; the log says "Mode: Joints (chosen)", "Mode: Play (the design
//   is read-only)".
// - Play's joint drags show the components moved along their joints, view
//   only (MainWindowJoints.cpp): kept on release until Reset Pose, leaving
//   Play or the next refresh of the design.
#include "MainWindow.hpp"

#include <exception>

#include <QAction>
#include <QApplication>
#include <QCursor>
#include <QJsonObject>
#include <QMenu>
#include <QToolButton>
#include <QtLogging>

#include "files/ProjectIndicator.hpp"
#include "framework/Command.hpp"
#include "framework/CommandRegistry.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

constexpr MovementLevel kLevels[] = {MovementLevel::Play, MovementLevel::Joints, MovementLevel::Full};

// The commands' icons (app/icons).
const char* levelIcon(MovementLevel level) {
  switch (level) {
  case MovementLevel::Play:
    return "move-along-all";
  case MovementLevel::Joints:
    return "joint";
  case MovementLevel::Full:
    break;
  }
  return "move";
}

} // namespace

void MainWindow::registerMovementCommands() {
  CommandDef mode;
  mode.id = QStringLiteral("assemble.mode");
  mode.name = tr("Mode");
  mode.icon = QStringLiteral("drive-joint");
  mode.kind = CommandDef::Kind::Action;
  mode.mode = CommandDef::Mode::Model;
  mode.run = [this] { showMovementMenu(); };
  mode.tooltip = tr("How components move in this window: Play, Joints or Full");
  mode.keywords = {QStringLiteral("movement"), QStringLiteral("assembly mode"), QStringLiteral("play"),
                   QStringLiteral("joints"),   QStringLiteral("full"),          QStringLiteral("drag"),
                   QStringLiteral("lock components")};
  m_registry->add(mode);
  for (const MovementLevel level : kLevels) {
    CommandDef def;
    def.id = movementLevelCommand(level);
    def.name = movementLevelName(level);
    def.icon = QString::fromLatin1(levelIcon(level));
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Model;
    def.run = [this, level] { chooseMovementLevel(level, QStringLiteral("chosen")); };
    def.tooltip = movementLevelDescription(level);
    def.keywords = {QStringLiteral("mode"), QStringLiteral("movement")};
    // The policy keeps it out: disabled, saying why. A read-only window
    // alone does not: choosing it says how to start editing.
    def.enabled = [this, level] { return level <= m_movement.policy(); };
    def.disabledReason = [this, level] { return m_movement.refusal(level); };
    m_registry->add(def);
  }
  CommandDef cycle;
  cycle.id = QStringLiteral("assemble.mode_cycle");
  cycle.name = tr("Cycle Mode");
  cycle.icon = QStringLiteral("drive-joint");
  cycle.kind = CommandDef::Kind::Action;
  cycle.mode = CommandDef::Mode::Model;
  cycle.run = [this] { chooseMovementLevel(m_movement.next(), QStringLiteral("cycled")); };
  cycle.tooltip = tr("Goes on to the next Mode the window allows: Play, Joints, Full");
  cycle.keywords = {QStringLiteral("mode"), QStringLiteral("movement"), QStringLiteral("next mode")};
  m_registry->add(cycle);
}

void MainWindow::setUpMovementLevel() {
  for (const MovementLevel level : kLevels) {
    if (QAction* action = m_registry->action(movementLevelCommand(level))) {
      action->setCheckable(true);
    }
  }
  followMovementCeiling();
  movementLevelChanged(m_movement.level(), QStringLiteral("a new window"));
}

bool MainWindow::keepsNoChange() const { return windowReadOnly() || m_movement.level() == MovementLevel::Play; }

QString MainWindow::keepsNoChangeReason() const {
  if (windowReadOnly()) {
    return readOnlyReason();
  }
  if (m_movement.level() == MovementLevel::Play) {
    return tr("The Mode is Play, which keeps no change of the design: choose Joints or Full under Mode to change "
              "it.");
  }
  return QString();
}

QString MainWindow::posingRefusal() const {
  if (m_movement.level() != MovementLevel::Joints) {
    return QString();
  }
  return tr("The Mode is Joints: components move only along their joints and are not posed. Choose Play or Full "
            "under Mode to pose them.");
}

void MainWindow::chooseMovementLevel(MovementLevel level, const QString& from) {
  const MovementLevel before = m_movement.level();
  const QString name = movementLevelName(level);
  if (!m_movement.allowed(level)) {
    const QString why = m_movement.refusal(level);
    if (level <= m_movement.policy()) {
      // Read-only alone keeps it out: kept as chosen, taken once editing
      // starts; the read-only band offers the ways to edit.
      m_movement.choose(level);
      showError(tr("%1 keeps changes: %2. %3").arg(name, why, readOnlyReason()));
    } else {
      showError(tr("%1 is not allowed: %2.").arg(name, why));
    }
    qInfo().noquote() << QStringLiteral("Mode: %1 refused: %2").arg(movementLevelId(level), why);
    movementLevelChanged(before, QStringLiteral("unchanged"));
    return;
  }
  if (m_movement.choose(level)) {
    movementLevelChanged(before, from);
    showHint(tr("Mode: %1. %2.").arg(name, movementLevelDescription(level)));
  } else {
    movementLevelChanged(before, QStringLiteral("unchanged"));
  }
}

void MainWindow::followMovementCeiling() {
  const DocumentSnapshot::Component* root = m_snapshot.component(QStringLiteral("C0"));
  const MovementLevel policy = movementLevelOfPolicy(root != nullptr ? root->policyMovement : QString());
  const MovementLevel before = m_movement.level();
  const bool readOnly = windowReadOnly();
  const bool wasReadOnly = m_movement.readOnly();
  if (m_movement.setLimits(readOnly, policy)) {
    const QString why = readOnly != wasReadOnly
                            ? (readOnly ? QStringLiteral("the design is read-only") : QStringLiteral("editing again"))
                            : QStringLiteral("the design policy");
    movementLevelChanged(before, why);
    return;
  }
  // A design read since (a new document) starts at Full in the model: it is
  // told the window's level again.
  if (!modelBusy()) {
    try {
      const QString inModel =
          queryObject({{QStringLiteral("query"), QStringLiteral("movement_level")}}).value(QStringLiteral("level")).toString();
      if (!inModel.isEmpty() && inModel != movementLevelId(m_movement.level())) {
        movementLevelChanged(m_movement.level(), QStringLiteral("a design read"));
      }
      // And that the window asks before keeping a change that moves
      // components off assembly constraints (mitcad#5818): a new document
      // asks nothing until it is told.
      if (!queryObject({{QStringLiteral("query"), QStringLiteral("constraint_question")}})
               .value(QStringLiteral("ask"))
               .toBool()) {
        tellConstraintQuestions();
      }
    } catch (const std::exception& e) {
      qDebug().noquote() << QStringLiteral("Mode: the model's level not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    }
  }
}

void MainWindow::movementLevelChanged(MovementLevel before, const QString& why) {
  const MovementLevel now = m_movement.level();
  // The model refuses kept moves beyond the level (`set_movement_level`):
  // the window's own state, allowed read-only and in Play.
  const QString id = movementLevelId(now);
  if (!modelBusy()) {
    try {
      command({{QStringLiteral("cmd"), QStringLiteral("set_movement_level")}, {QStringLiteral("level"), id}});
      m_movementSent = id;
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Mode: the model was not told %1: %2")
                                  .arg(id, logname::text(QString::fromUtf8(e.what())));
    }
  } else {
    whenIdle(this, [this] { movementLevelChanged(m_movement.level(), QStringLiteral("the model idle again")); });
  }
  for (const MovementLevel level : kLevels) {
    if (QAction* action = m_registry->action(movementLevelCommand(level))) {
      action->setChecked(level == now);
    }
  }
  if (m_indicator != nullptr) {
    m_indicator->setModeText(m_movement.indicatorText(),
                             tr("Mode %1: %2").arg(movementLevelName(now), movementLevelDescription(now)));
  }
  if (now == before && why == QLatin1String("unchanged")) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Mode: %1 (%2)").arg(movementLevelName(now), why);
  // Leaving Play shows the components where they are built again.
  if (before == MovementLevel::Play && now != MovementLevel::Play && m_playMoved) {
    clearPlayMotion(QStringLiteral("leaving Play"));
    whenIdle(this, [this] { refreshScene(); });
  }
  if (now != before) {
    updateActions();
  }
}

void MainWindow::showMovementMenu() {
  auto* menu = new QMenu(this);
  menu->setObjectName(QStringLiteral("movementModeMenu"));
  menu->setAttribute(Qt::WA_DeleteOnClose);
  menu->setToolTipsVisible(true);
  QStringList entries;
  for (const MovementLevel level : kLevels) {
    QAction* action = m_registry->action(movementLevelCommand(level));
    if (action == nullptr) {
      continue;
    }
    menu->addAction(action);
    entries << QStringLiteral("%1%2%3").arg(action->text(), action->isChecked() ? QStringLiteral(" (checked)") : QString(),
                                            action->isEnabled() ? QString() : QStringLiteral(" (disabled)"));
  }
  // Under the Mode button the pointer is on, else at the pointer.
  QPoint at = QCursor::pos();
  if (auto* button = qobject_cast<QToolButton*>(QApplication::widgetAt(at))) {
    at = button->mapToGlobal(QPoint(0, button->height()));
  }
  qInfo().noquote() << QStringLiteral("Mode menu: %1").arg(entries.join(QStringLiteral(", ")));
  menu->popup(at);
}

void MainWindow::keepPlayMotion(const QString& name) {
  m_playMoved = true;
  showHint(tr("%1 is shown moved (Play): nothing is kept, and Measure and other picks use where the components are "
              "built. Reset Pose or leaving Play shows them there again.")
               .arg(name));
  qInfo().noquote() << QStringLiteral("Play: %1 shown moved along its joints, nothing kept").arg(name);
}

void MainWindow::clearPlayMotion(const QString& why) {
  if (!m_playMoved) {
    return;
  }
  m_playMoved = false;
  qInfo().noquote() << QStringLiteral("Play: components shown where they are built again (%1)").arg(why);
}

void MainWindow::resetPlayMotion() {
  clearPlayMotion(QStringLiteral("Reset Pose"));
  refreshScene();
}

} // namespace mitcad
