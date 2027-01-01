// SPDX-License-Identifier: MIT
// Cycle Bodies (mitcad#3251, GitHub mitcad/Mitcad#900 and #903;
// app/COMMANDS.md "Cycle Bodies", framework/BodyCycle.hpp): N in the 3D view
// selects the shown body placements one at a time in the Browser's order,
// each revealed in the Browser (its folded rows opened, those opened for the
// one before folded again unless they hold this one too). As it is
// selected, V (Hide/Show) and Isolate act on it as normal undoable edits.
// What a step does is View › Body Cycle's choice, remembered: Highlight
// Only, Focused See-Through or Others See-Through, temporary looks of the
// view (displayBodies). The press after the last placement and End Cycle
// (View › Body Cycle, the 3D view's context menu) end it: the cycle's
// selection, looks and opened rows go, what the user changed meanwhile
// stays. The cycle itself makes no document edit and no undo step.
#include "MainWindow.hpp"

#include "browser/BrowserController.hpp"
#include "browser/BrowserPanel.hpp"
#include "framework/CommandRegistry.hpp"

#include <QAction>
#include <QActionGroup>
#include <QJsonArray>
#include <QJsonObject>
#include <QSet>
#include <QSettings>
#include <QStringList>
#include <QtLogging>

namespace mitcad {

namespace {

const QString kStepSetting = QStringLiteral("view/bodyCycleStep");

// The step commands with their steps.
struct StepCommand {
  const char* id;
  BodyCycle::Step step;
};
constexpr StepCommand kStepCommands[] = {
    {"view.body_cycle_highlight", BodyCycle::Step::Highlight},
    {"view.body_cycle_focused_see_through", BodyCycle::Step::FocusedSeeThrough},
    {"view.body_cycle_others_see_through", BodyCycle::Step::OthersSeeThrough},
};

QString occurrencePath(const QJsonValue& uids) {
  QStringList path;
  for (const QJsonValue& uid : uids.toArray()) {
    path << uid.toString();
  }
  return path.join(QLatin1Char('/'));
}

} // namespace

void MainWindow::registerBodyCycle() {
  m_bodyCycle.setStep(BodyCycle::stepOf(QSettings().value(kStepSetting).toString()));
  CommandDef cycle;
  cycle.id = QStringLiteral("view.cycle_bodies");
  cycle.name = tr("Cycle Bodies");
  cycle.icon = QStringLiteral("body");
  cycle.tooltip = tr("Selects the next shown body in turn and reveals it in the Browser");
  cycle.kind = CommandDef::Kind::Action;
  cycle.mode = CommandDef::Mode::Model;
  cycle.shortcut = QKeySequence(Qt::Key_N);
  cycle.keywords = {QStringLiteral("cycle"),  QStringLiteral("next"),        QStringLiteral("body"),
                    QStringLiteral("bodies"), QStringLiteral("step"),        QStringLiteral("transparent"),
                    QStringLiteral("hide"),   QStringLiteral("see-through"), QStringLiteral("inspect")};
  cycle.run = [this] { cycleBodies(); };
  m_registry->add(cycle);
  CommandDef end;
  end.id = QStringLiteral("view.end_body_cycle");
  end.name = tr("End Cycle");
  end.icon = QStringLiteral("cancel");
  end.tooltip = tr("Ends Cycle Bodies and takes back its highlight, looks and opened Browser rows");
  end.kind = CommandDef::Kind::Action;
  end.mode = CommandDef::Mode::Model;
  end.keywords = {QStringLiteral("cycle"), QStringLiteral("end"), QStringLiteral("stop"), QStringLiteral("bodies")};
  end.enabled = [this] { return m_bodyCycle.isActive(); };
  end.disabledReason = [] { return tr("Cycle Bodies is not running"); };
  end.run = [this] { endBodyCycle(); };
  m_registry->add(end);
  // What a step does: a choice of three, as View › Camera's.
  const QString names[] = {tr("Highlight Only"), tr("Focused See-Through"), tr("Others See-Through")};
  const QString tips[] = {
      tr("Cycle Bodies selects each body in turn and changes no look"),
      tr("Cycle Bodies draws the body in turn see-through"),
      tr("Cycle Bodies draws every other shown body see-through, the body in turn opaque")};
  for (int i = 0; i < 3; ++i) {
    CommandDef choice;
    choice.id = QString::fromLatin1(kStepCommands[i].id);
    choice.name = names[i];
    choice.icon = i == 0 ? QStringLiteral("select") : QStringLiteral("eye-half");
    choice.tooltip = tips[i];
    choice.kind = CommandDef::Kind::Action;
    choice.mode = CommandDef::Mode::Any;
    choice.duringCommands = true; // a setting of the view's, no design change
    choice.keywords = {QStringLiteral("cycle"), QStringLiteral("bodies"), QStringLiteral("step"),
                       QStringLiteral("transparent"), QStringLiteral("see-through")};
    const BodyCycle::Step step = kStepCommands[i].step;
    choice.run = [this, step] { setBodyCycleStep(step); };
    m_registry->add(choice);
  }
}

void MainWindow::syncBodyCycleActions() {
  QActionGroup* group = nullptr;
  for (const StepCommand& command : kStepCommands) {
    QAction* action = m_registry->action(QString::fromLatin1(command.id));
    if (action == nullptr) {
      continue;
    }
    action->setCheckable(true);
    if (group == nullptr) {
      group = action->actionGroup() != nullptr ? action->actionGroup() : new QActionGroup(this);
    }
    if (action->actionGroup() == nullptr) {
      group->addAction(action);
    }
    action->setChecked(command.step == m_bodyCycle.step());
  }
}

QVector<CyclePlace> MainWindow::cyclePlaces() const {
  // What the view shows: a light bulb on (its own and its parents'), not
  // isolated out.
  QVector<CyclePlace> listed;
  QSet<QString> shown;
  for (const QJsonValue& value : queryArray(QStringLiteral("instances"))) {
    const QJsonObject instance = value.toObject();
    const CyclePlace place{instance.value(QStringLiteral("body")).toString(),
                           occurrencePath(instance.value(QStringLiteral("path")))};
    if (!place.isValid() || !instance.value(QStringLiteral("visible")).toBool(true) ||
        !isIsolated(place.body, place.occurrence) || shown.contains(place.key())) {
      continue;
    }
    shown.insert(place.key());
    listed.append(place);
  }
  // In the Browser's order; a shown body without a row of its own after
  // them, as the design lists it.
  QVector<CyclePlace> ordered;
  QSet<QString> taken;
  if (m_controller != nullptr && m_controller->browser() != nullptr) {
    for (const SelectionItem& item : m_controller->browser()->bodyRowItems()) {
      const CyclePlace place{item.owner, item.occurrence};
      if (shown.contains(place.key()) && !taken.contains(place.key())) {
        taken.insert(place.key());
        ordered.append(place);
      }
    }
  }
  for (const CyclePlace& place : std::as_const(listed)) {
    if (!taken.contains(place.key())) {
      ordered.append(place);
    }
  }
  return ordered;
}

SelectionItem MainWindow::cycleItem(const CyclePlace& place) const {
  SelectionItem item{SelectKind::Body, place.body, QString(), QString(), place.occurrence};
  if (m_snapshot.bodies.value(place.body).mesh) {
    item.geometry = QStringLiteral("mesh"); // as the view's picks and the Browser's rows have it
  }
  return item;
}

void MainWindow::cycleBodies() {
  if (modelBusy()) {
    // The design as it is once the computation has ended.
    whenIdle(this, [this] { cycleBodies(); });
    return;
  }
  if (m_mode != Mode::Idle || m_session) {
    return; // the 3D view's key alone
  }
  const QVector<CyclePlace> shown = cyclePlaces();
  const CyclePlace before = m_bodyCycle.current();
  const bool lookedBefore = m_bodyCycle.changesLooks();
  switch (m_bodyCycle.advance(shown)) {
  case BodyCycle::Move::Empty:
    showStatus(tr("No bodies are shown to cycle through."), NoticeLevel::Information);
    qDebug().noquote() << "Cycle Bodies: no body shown";
    return;
  case BodyCycle::Move::Ended:
    finishBodyCycle(before, lookedBefore, QStringLiteral("after the last body"));
    return;
  case BodyCycle::Move::Started:
    qDebug().noquote() << QStringLiteral("Cycle Bodies started: %1 bodies shown, step %2")
                              .arg(shown.size())
                              .arg(BodyCycle::stepId(m_bodyCycle.step()));
    focusCyclePlace(static_cast<int>(shown.indexOf(m_bodyCycle.current())) + 1, static_cast<int>(shown.size()));
    updateActions(); // End Cycle
    return;
  case BodyCycle::Move::Moved:
    focusCyclePlace(static_cast<int>(shown.indexOf(m_bodyCycle.current())) + 1, static_cast<int>(shown.size()));
    return;
  }
}

void MainWindow::focusCyclePlace(int at, int shown) {
  const CyclePlace& place = m_bodyCycle.current();
  const SelectionItem item = cycleItem(place);
  // The Browser: the rows the cycle opened for the one before folded again,
  // unless they hold this one too; then this one's folded rows opened.
  if (m_controller != nullptr && m_controller->browser() != nullptr) {
    BrowserPanel* browser = m_controller->browser();
    const QStringList above = browser->keysAbove(item);
    QVector<BrowserPanel::OpenedRow> kept;
    QVector<BrowserPanel::OpenedRow> fold;
    for (const BrowserPanel::OpenedRow& row : std::as_const(m_cycleOpened)) {
      (above.contains(row.key) ? kept : fold).append(row);
    }
    if (!fold.isEmpty()) {
      QStringList paths;
      for (const BrowserPanel::OpenedRow& row : std::as_const(fold)) {
        paths << browser->rowPathOf(row.key);
      }
      browser->foldRowKeys(fold);
      qDebug().noquote() << QStringLiteral("Cycle Bodies folded: %1").arg(paths.join(QStringLiteral(", ")));
    }
    const QVector<BrowserPanel::OpenedRow> opened = browser->openAbove(item);
    if (!opened.isEmpty()) {
      QStringList paths;
      for (const BrowserPanel::OpenedRow& row : opened) {
        paths << browser->rowPathOf(row.key);
      }
      qDebug().noquote() << QStringLiteral("Cycle Bodies opened: %1").arg(paths.join(QStringLiteral(", ")));
    }
    m_cycleOpened = kept + opened;
  }
  qDebug().noquote() << QStringLiteral("Cycle Bodies: %1, %2 of %3")
                            .arg(place.key())
                            .arg(at)
                            .arg(shown);
  // Selected: highlighted in the view, its row selected and scrolled to,
  // and V and Isolate act on it.
  setSelection({item});
  if (m_bodyCycle.changesLooks()) {
    showBodies();
  }
}

void MainWindow::endBodyCycle() {
  if (modelBusy()) {
    whenIdle(this, [this] { endBodyCycle(); });
    return;
  }
  const CyclePlace last = m_bodyCycle.current();
  const bool looked = m_bodyCycle.changesLooks();
  if (!m_bodyCycle.end()) {
    qDebug().noquote() << "End Cycle: Cycle Bodies is not running";
    return;
  }
  finishBodyCycle(last, looked, QStringLiteral("End Cycle"));
}

void MainWindow::finishBodyCycle(const CyclePlace& last, bool redraw, const QString& why) {
  // The rows it opened folded again; the selection cleared while it is
  // still the cycle's (a selection of the user's own stays); its looks
  // gone. A hide, a deletion or a Transparent of the user's stays.
  if (m_controller != nullptr && m_controller->browser() != nullptr && !m_cycleOpened.isEmpty()) {
    BrowserPanel* browser = m_controller->browser();
    QStringList paths;
    for (const BrowserPanel::OpenedRow& row : std::as_const(m_cycleOpened)) {
      paths << browser->rowPathOf(row.key);
    }
    browser->foldRowKeys(m_cycleOpened);
    qDebug().noquote() << QStringLiteral("Cycle Bodies folded: %1").arg(paths.join(QStringLiteral(", ")));
  }
  m_cycleOpened.clear();
  if (m_selection.size() == 1 && m_selection.constFirst() == cycleItem(last)) {
    setSelection({});
  }
  if (redraw) {
    showBodies();
  }
  updateActions(); // End Cycle
  showStatus(tr("Cycle Bodies ended."), NoticeLevel::Information);
  qDebug().noquote() << QStringLiteral("Cycle Bodies ended: %1").arg(why);
}

void MainWindow::setBodyCycleStep(BodyCycle::Step step) {
  if (modelBusy()) {
    whenIdle(this, [this, step] { setBodyCycleStep(step); });
    return;
  }
  const bool changed = step != m_bodyCycle.step();
  m_bodyCycle.setStep(step);
  QSettings().setValue(kStepSetting, BodyCycle::stepId(step));
  syncBodyCycleActions();
  qDebug().noquote() << QStringLiteral("Cycle Bodies step: %1").arg(BodyCycle::stepId(step));
  // A running cycle's looks follow at once.
  if (changed && m_bodyCycle.isActive()) {
    showBodies();
  }
}

void MainWindow::dropBodyCycle() {
  // The document goes: its rows and looks go with it.
  m_bodyCycle.end();
  m_cycleOpened.clear();
}

} // namespace mitcad
