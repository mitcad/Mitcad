// SPDX-License-Identifier: MIT
// Cycling the sketch's drawing-tool families from the keyboard
// (mitcad#4711, GitHub mitcad/Mitcad#1606, app/COMMANDS.md "Cycling the
// sketch tool families"; the order and the steps in
// sketch/SketchToolCycle.hpp): Cycle Lines, Cycle Rectangles, Cycle Circles
// and Cycle Arcs, Next Sketch Tool and Previous Sketch Tool, all without
// default keys in the Sketch context of Keyboard Shortcuts. A press starts
// the variant through trigger(), as its own key or button would: the tool
// switch, the checked action, Repeat and Recent Commands name that variant.
// The variant that runs shows on its family's toolbar split button.

#include "MainWindow.hpp"

#include <algorithm>
#include <functional>

#include <QAbstractSpinBox>
#include <QAction>
#include <QApplication>
#include <QComboBox>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QTextEdit>
#include <QtLogging>

#include "framework/CommandLayout.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/HeldKeyWatch.hpp"
#include "framework/Ribbon.hpp"
#include "framework/ToolVariants.hpp"
#include "sketch/Sketch3dController.hpp"
#include "sketch/SketchToolCycle.hpp"

namespace mitcad {
namespace {

// A field that takes typing, outside the command search: it keeps the key.
bool fieldKeepsKeys(const QWidget* widget) {
  if (widget == nullptr) {
    return false;
  }
  for (const QWidget* up = widget; up != nullptr; up = up->parentWidget()) {
    if (up->objectName().startsWith(QLatin1String("commandSearch"))) {
      return false; // the search ran the command
    }
  }
  if (const auto* combo = qobject_cast<const QComboBox*>(widget)) {
    return combo->isEditable();
  }
  return qobject_cast<const QLineEdit*>(widget) != nullptr ||
         qobject_cast<const QAbstractSpinBox*>(widget) != nullptr ||
         qobject_cast<const QTextEdit*>(widget) != nullptr || qobject_cast<const QPlainTextEdit*>(widget) != nullptr;
}

} // namespace

void MainWindow::registerSketchToolCycleCommands() {
  const auto add = [this](const QString& id, const QString& name, const char* icon, const QString& tooltip,
                          const std::function<bool()>& enabled, const std::function<QString()>& reason) {
    CommandDef def;
    def.id = id;
    def.name = name;
    def.icon = QString::fromLatin1(icon);
    def.tooltip = tooltip;
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Sketch;
    // No default keys: the user binds them in Keyboard Shortcuts.
    def.keywords = {QStringLiteral("cycle"), QStringLiteral("variant"), QStringLiteral("family")};
    def.enabled = enabled;
    def.disabledReason = reason;
    def.run = [this, id] { runSketchToolCycle(id); };
    m_registry->add(def);
  };
  // A family's command: available while one of its variants is.
  const auto familyEnabled = [this](const QString& id) {
    return [this, id] {
      const QStringList variants = sketch::toolCycleVariants(commandLayout(), sketch::toolCycleFamilyPath(id));
      return std::any_of(variants.cbegin(), variants.cend(), [this](const QString& variant) {
        const CommandDef* def = m_registry->find(variant);
        return def != nullptr && isAvailable(*def);
      });
    };
  };
  const auto noVariant = [] { return tr("none of its tools applies here"); };
  add(QStringLiteral("sketch.cycle_lines"), tr("Cycle Lines"), "line",
      tr("Starts the Lines tools in turn, the first one when none runs"),
      familyEnabled(QStringLiteral("sketch.cycle_lines")), noVariant);
  add(QStringLiteral("sketch.cycle_rectangles"), tr("Cycle Rectangles"), "rectangle",
      tr("Starts the Rectangles tools in turn, the first one when none runs"),
      familyEnabled(QStringLiteral("sketch.cycle_rectangles")), noVariant);
  add(QStringLiteral("sketch.cycle_circles"), tr("Cycle Circles"), "circle",
      tr("Starts the Circles tools in turn, the first one when none runs"),
      familyEnabled(QStringLiteral("sketch.cycle_circles")), noVariant);
  add(QStringLiteral("sketch.cycle_arcs"), tr("Cycle Arcs"), "arc-3pt",
      tr("Starts the Arcs tools in turn, the first one when none runs"),
      familyEnabled(QStringLiteral("sketch.cycle_arcs")), noVariant);
  // Next and Previous: only while a variant of a family runs.
  const auto running = [this] { return !sketch::toolCycleFamilyOf(commandLayout(), runningSketchTool()).isEmpty(); };
  const auto noneRuns = [] { return tr("only while a line, rectangle, circle or arc tool is on"); };
  add(QString::fromLatin1(sketch::kNextSketchToolCommand), tr("Next Sketch Tool"), "view-arrow-right",
      tr("Starts the next tool of the family of the tool that runs"), running, noneRuns);
  add(QString::fromLatin1(sketch::kPreviousSketchToolCommand), tr("Previous Sketch Tool"), "view-arrow-left",
      tr("Starts the previous tool of the family of the tool that runs"), running, noneRuns);
}

void MainWindow::setUpSketchToolCycleKeys() {
  // A held key does not race through the variants: one start per press.
  for (const QString& id : sketch::toolCycleCommands() +
                               QStringList{QString::fromLatin1(sketch::kNextSketchToolCommand),
                                           QString::fromLatin1(sketch::kPreviousSketchToolCommand)}) {
    if (QAction* action = m_registry->action(id)) {
      action->setAutoRepeat(false);
    }
  }
  // The repeats Qt does not mark (HeldKeyWatch): seen by the application's
  // filter before their shortcut runs.
  m_heldKeys = new HeldKeyWatch(this);
  qApp->installEventFilter(m_heldKeys);
}

QString MainWindow::runningSketchTool() const {
  if (m_mode != Mode::Sketch) {
    return QString();
  }
  // A 3D sketch's drawing tool, by the command that runs it there.
  if (m_sketch3d != nullptr && m_sketch3d->isActive()) {
    return m_sketch3d->toolActive() ? sketch::Sketch3dController::toolCommand(m_sketch3d->tool()) : QString();
  }
  return m_checkedSketchTool;
}

void MainWindow::noteRunningSketchTool() {
  const QString running = runningSketchTool();
  if (m_ribbon != nullptr) {
    m_ribbon->showRunningVariant(running);
  }
  // Next and Previous Sketch Tool follow at once (their keys too).
  const bool step = !sketch::toolCycleFamilyOf(commandLayout(), running).isEmpty();
  for (const char* id : {sketch::kNextSketchToolCommand, sketch::kPreviousSketchToolCommand}) {
    const CommandDef* def = m_registry->find(QString::fromLatin1(id));
    if (QAction* action = m_registry->action(QString::fromLatin1(id)); action != nullptr && def != nullptr) {
      action->setEnabled(step && isAvailable(*def));
    }
  }
}

bool MainWindow::runSketchToolCycle(const QString& id) {
  if (!sketch::isToolCycleCommand(id)) {
    return false;
  }
  // A held key starts one variant: its repeats start nothing.
  if (m_heldKeys != nullptr && m_heldKeys->repeating()) {
    qDebug().noquote() << QStringLiteral("Held key repeats %1: no other tool").arg(id);
    return true;
  }
  // A field with the keyboard keeps its input; a dialog's editing is not
  // interrupted.
  if (QApplication::activeModalWidget() != nullptr || fieldKeepsKeys(QApplication::focusWidget())) {
    qInfo().noquote() << QStringLiteral("Tool family cycle %1: left to the field or dialog with the keyboard").arg(id);
    return true;
  }
  const CommandLayout& layout = commandLayout();
  const QString running = runningSketchTool();
  const QString familyPath = sketch::toolCycleFamilyPath(id);
  const bool entering = !familyPath.isEmpty();
  const QString path = entering ? familyPath : sketch::toolCycleFamilyOf(layout, running);
  const int step = id == QLatin1String(sketch::kPreviousSketchToolCommand) ? -1 : 1;
  QString entry;
  if (entering) {
    const ToolVariants& variants = ToolVariants::instance();
    entry = sketch::toolCycleEntry(variants.remember(), variants.sync(), variants.chosen(path));
  }
  const QString target = sketch::toolCycleTarget(
      sketch::toolCycleVariants(layout, path), running, entry, step, entering, [this](const QString& variant) {
        const CommandDef* def = m_registry->find(variant);
        return def != nullptr && isAvailable(*def);
      });
  // "Tool family cycle sketch.cycle_rectangles: sketch.rectangle -> sketch.rectangle_3pt", for UI tests.
  qInfo().noquote() << QStringLiteral("Tool family cycle %1: %2 -> %3")
                           .arg(id, running.isEmpty() ? QStringLiteral("none") : running,
                                target.isEmpty() ? QStringLiteral("none") : target);
  if (!target.isEmpty()) {
    trigger(target); // as its own key: the tool switch, Repeat, Recent Commands
  }
  return true;
}

} // namespace mitcad
