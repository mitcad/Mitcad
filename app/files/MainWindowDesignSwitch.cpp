// SPDX-License-Identifier: MIT
// Every open design within reach (mitcad#4515, GitHub mitcad/Mitcad#1557):
// the commands Open Designs…, Next Design, Previous Design, Next Tab and
// Previous Tab. Their keys are changed in Keyboard Shortcuts like any
// command's and listed in Help › Keyboard and Mouse Overview; the document
// frame takes them itself (DocumentFrame::eventFilter, installedCommandKeys), so
// that they work from text fields and in a design lent to Edit in Place.
#include "../MainWindow.hpp"

#include <QAction>
#include <QGuiApplication>
#include <QKeySequence>

#include "../DocumentFrame.hpp"
#include "../framework/CommandRegistry.hpp"

namespace mitcad {

void MainWindow::registerDesignSwitchCommands() {
  const auto def = [](const char* id, const QString& name, const char* icon, const QString& tooltip,
                      const QKeySequence& key, std::function<void()> run) {
    CommandDef d;
    d.id = QString::fromLatin1(id);
    d.name = name;
    d.icon = QString::fromLatin1(icon);
    d.tooltip = tooltip;
    d.shortcut = key;
    d.kind = CommandDef::Kind::Action;
    // Everywhere, also while a command's panel is open: opening, moving
    // through or closing the list accepts or cancels nothing.
    d.mode = CommandDef::Mode::Any;
    d.duringCommands = true;
    d.run = std::move(run);
    return d;
  };
  CommandDef list = def("window.open_designs", tr("Open Designs…"), "timeline-window",
                        tr("Lists every open design, with a search, and shows the one chosen"),
                        QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_A),
                        [this] { DocumentFrame::openDesignsList(this); });
  list.keywords = {QStringLiteral("tabs"), QStringLiteral("windows"), QStringLiteral("designs"),
                   QStringLiteral("switch")};
  m_registry->add(list);
  // Run from a menu or the command search (no modifier held) they switch
  // at once; by their keys the frame runs them with the key's modifiers.
  m_registry->add(def("window.next_design", tr("Next Design"), "view-arrow-right",
                      tr("Shows the design shown before this one, or the next tab in tab order"),
                      QKeySequence(Qt::CTRL | Qt::Key_Tab),
                      [this] { DocumentFrame::switchDesign(this, 1, QGuiApplication::keyboardModifiers()); }));
  m_registry->add(def("window.previous_design", tr("Previous Design"), "view-arrow-left",
                      tr("Shows the design shown least recently, or the previous tab in tab order"),
                      QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_Tab),
                      [this] { DocumentFrame::switchDesign(this, -1, QGuiApplication::keyboardModifiers()); }));
  m_registry->add(def("window.next_tab", tr("Next Tab"), "view-arrow-right", tr("Shows the design of the tab on the right"),
                      QKeySequence(Qt::CTRL | Qt::Key_PageDown), [this] { DocumentFrame::stepTab(this, 1); }));
  m_registry->add(def("window.previous_tab", tr("Previous Tab"), "view-arrow-left",
                      tr("Shows the design of the tab on the left"), QKeySequence(Qt::CTRL | Qt::Key_PageUp),
                      [this] { DocumentFrame::stepTab(this, -1); }));
}

QList<QKeySequence> MainWindow::installedCommandKeys(const QString& id) const {
  const QAction* action = m_registry != nullptr ? m_registry->action(id) : nullptr;
  return action != nullptr ? action->shortcuts() : QList<QKeySequence>{};
}

} // namespace mitcad
