// SPDX-License-Identifier: MIT
// Measure over a modeling command (mitcad#2769, GitHub mitcad/Mitcad#823;
// CommandDef::opensOverCommands, app/COMMANDS.md "Measure during a
// command"). Measure (I, Solid › Inspect › Measure) opens while Extrude or
// another modeling command is open: the command is set aside with its
// inputs, picks and preview (CommandSession::suspend: nothing of it drawn or
// picked meanwhile), Measure's panel takes picks of its own, and its Close
// or Esc brings the command's panel back as it was (CommandSession::resume:
// its preview drawn again, its active input picking again). Measure changes
// nothing in the design: no undo step of its own; the light bulbs and
// Isolate meanwhile go outside the command's undo range as they do with the
// command's panel open (MainWindow::runVisibilityCommands). The command
// keeps sole control of its inputs and its edit of the design: no other
// command starts over it, Undo waits, and work that arrives waits for the
// command (arrivalGate).
#include "MainWindow.hpp"

#include <utility>

#include <QStackedWidget>
#include <QtLogging>

#include "OcctViewer.hpp"
#include "framework/CommandSession.hpp"
#include "framework/EndingStep.hpp"

namespace mitcad {

QString MainWindow::overCommandRefusal(const CommandDef& def) const {
  if (!def.opensOverCommands || m_mode != Mode::Command || !m_session) {
    return QString();
  }
  // Over Measure itself, or another inspection: that one closes first.
  if (m_session->def().changesNoDesign) {
    return tr("close %1 first").arg(m_session->def().name);
  }
  // A command of a sketch, one set aside already (a sketch it edits, its
  // motion animated), one whose OK is on its way, or a frontend whose
  // commands compute asynchronously: as any other command.
  if (m_overSession || m_sketchingSession || m_commandInSketch || m_session->suspended() ||
      m_session->commitPending() || m_session->def().sketchCommand || asynchronousCommands()) {
    return tr("finish or cancel the open command first");
  }
  return QString();
}

bool MainWindow::opensOverCommand(const CommandDef& def) const {
  return def.opensOverCommands && m_mode == Mode::Command && m_session && overCommandRefusal(def).isEmpty();
}

void MainWindow::openOverCommand(const CommandDef& def) {
  if (!opensOverCommand(def)) {
    return;
  }
  const QPointer<CommandSession> held = m_session;
  const QString name = held->def().name;
  // What Measure measures: the design as the model has it now, never the
  // command's preview (drawn only, and set aside with it).
  const QString notice = held->isEditing()
                             ? tr("Measures the design as rolled back for the edit, without the preview of %1.")
                                   .arg(name)
                             : tr("Measures the design as it is, without the preview of %1.").arg(name);
  held->suspend(QStringLiteral("while %1 is open").arg(def.name));
  m_overSession = held;
  m_overPage = m_panelScroll;
  // The sketches the command shows for its time stay shown (and pickable)
  // under Measure too.
  const CommandSketches sketches = m_commandSketches;
  m_session = nullptr;
  m_mode = Mode::Idle;
  qDebug().noquote() << QStringLiteral("%1 opens over %2, which waits set aside").arg(def.name, name);
  startFeatureCommand(def);
  if (!m_overSession) {
    return; // its panel failed and closed again: the command's is back already (mitcad#8175)
  }
  if (!m_session || m_session.data() == held.data()) {
    // It did not open (its reason is shown): the command's panel at once.
    m_commandSketches = sketches;
    returnToOverCommand(def.name);
    return;
  }
  m_commandSketches = sketches;
  if (!m_commandSketches.used().isEmpty()) {
    showProfiles();
    showSketches();
  }
  m_session->setActivationNotice(notice);
  updateActions();
}

void MainWindow::returnToOverCommand(const QString& closed) {
  const QPointer<CommandSession> held = std::exchange(m_overSession, nullptr);
  const QPointer<QWidget> page = std::exchange(m_overPage, nullptr);
  if (!held) {
    // The command ended meanwhile: the window as after any command.
    m_mode = Mode::Idle;
    m_commandPages->setCurrentWidget(m_idlePage);
    endCommandDockReveal(); // a Command dock shown for it closes again (mitcad#2857)
    CommandSketches ended = std::exchange(m_commandSketches, CommandSketches());
    refreshScene();
    endCommandSketches(std::move(ended));
    updateActions();
    qInfo().noquote() << QStringLiteral("%1 closed; the command under it had ended").arg(closed);
    return;
  }
  m_session = held;
  m_mode = Mode::Command;
  // The command's panel is the tool on again (mitcad#3253).
  noteGuideTool(QStringLiteral("ended"));
  m_panelScroll = page;
  if (page) {
    m_commandPages->setCurrentWidget(page);
  }
  // The bodies as the command shows them (an explode view Measure kept
  // goes), then its preview, highlights and picks.
  endingStep(QStringLiteral("back after %1, the scene").arg(closed), [this] { refreshScene(); });
  held->resume(true);
  updateActions();
  m_viewer->setFocus();
  qDebug().noquote() << QStringLiteral("%1 back after %2, with its inputs").arg(held->def().name, closed);
}

void MainWindow::cancelCommands() {
  // Measure's end brings back the command it was opened over
  // (returnToOverCommand), which goes next; a cancel that waits for a job
  // ends the loop, as one command's did.
  for (int guard = 0; guard < 3 && m_session; ++guard) {
    const QPointer<CommandSession> panel = m_session;
    panel->cancel();
    if (m_session.data() == panel.data()) {
      break;
    }
  }
}

} // namespace mitcad
