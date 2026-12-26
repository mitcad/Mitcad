// SPDX-License-Identifier: MIT
// Test steps that walk the interface (mitcad#1473): every command opened and
// closed again (walk-commands), every menu of the window filled
// (walk-menus), and the context menu of every row of the window's lists and
// trees opened and closed (walk-context-menus): the command walk, a command
// smoke test (tools/ui-command-walk.sh, mitcad#2793) that records every
// translation lookup it makes (MITCAD_RECORD_LOOKUPS, mitcad#2755). With
// MITCAD_LOG_UNTRANSLATED=1 in another language, the texts the filled menus
// show that no catalogue translated are logged (the languages' start checks,
// ui_language_start_run of tools/ui-language-lib.sh); see TestDriver.hpp.
#include "TestDriver.hpp"

#include <algorithm>
#include <functional>
#include <limits>
#include <utility>

#include <QAbstractItemModel>
#include <QAbstractItemView>
#include <QAction>
#include <QApplication>
#include <QContextMenuEvent>
#include <QCoreApplication>
#include <QDebug>
#include <QDialog>
#include <QMenu>
#include <QMenuBar>
#include <QModelIndex>
#include <QPointer>
#include <QRegularExpression>
#include <QSet>
#include <QStringList>
#include <QtLogging>

#include "../MainWindow.hpp"
#include "MessageBand.hpp"
#include "StepTimings.hpp"
#include "WalkSettle.hpp"

namespace mitcad {
namespace {

// How long the walk waits for one command's computation and windows to end.
constexpr qint64 kWalkCloseMs = 20000;
// How long the walk waits before it looks again after it closed something (a
// popup, a dialog, a window, the message history), pressed Esc, or found the
// model's computation ended: what that sets going (the dialog's event loop
// ending, the next dialog, the preview shown) has run by then. (It was
// 100 ms until mitcad#7042.) A window that comes later still is closed after
// the next command, or by the last look (walkNext).
constexpr qint64 kWalkAfterCloseMs = 30;
// Esc again, when the command it cancels is still open, after this long.
constexpr qint64 kWalkEscapeAgainMs = 100;
// How many of a walk's commands its slow line names, the slowest first.
constexpr qsizetype kWalkSlowest = 6;

// A menu entry's text as the log names it (no '&').
QString walkText(QString text) {
  text.remove(QLatin1Char('&'));
  return text.trimmed();
}

// The windows the walk closes: a dialog or window it opened, never a tool
// tip or a popup (closed as a popup).
bool closable(const QWidget* window) {
  const Qt::WindowType type = window->windowType();
  return type != Qt::ToolTip && type != Qt::Popup && type != Qt::SplashScreen &&
         type != Qt::Widget && type != Qt::SubWindow;
}

} // namespace

bool TestDriver::runWalkStep(const QString& name, const QStringList& a, int line) {
  const bool matches = name == QLatin1String("walk-commands") || name == QLatin1String("walk-menus") ||
                       name == QLatin1String("walk-context-menus");
  if (!matches) {
    return false;
  }
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (window == nullptr) {
    fail(line, QStringLiteral("%1 requires a document window").arg(name));
    return true;
  }
  // What stays open: the windows shown before the walk.
  m_walkKeep.clear();
  for (QWidget* top : QApplication::topLevelWidgets()) {
    if (top->isVisible()) {
      m_walkKeep.append(top);
    }
  }
  // The command open before the walk (a sketch) stays open too.
  m_walkCommand = window->activeCommandName();

  if (name == QLatin1String("walk-menus")) {
    // Each menu's entries as they are when it opens: aboutToShow fills the
    // menus made then (Open Recent, the windows' list).
    QSet<QMenu*> seen;
    int count = 0;
    std::function<void(QMenu*, const QString&)> visit = [&](QMenu* menu, const QString& path) {
      if (menu == nullptr || seen.contains(menu)) {
        return;
      }
      seen.insert(menu);
      ++count;
      qDebug().noquote() << QStringLiteral("Walk: menu %1").arg(path);
      emit menu->aboutToShow();
      for (QAction* entry : menu->actions()) {
        if (QMenu* sub = entry->menu()) {
          visit(sub, path + QLatin1Char('/') + walkText(entry->text()));
        }
      }
      emit menu->aboutToHide();
    };
    QWidget* top = topWindow();
    if (QMenuBar* bar = top->findChild<QMenuBar*>()) {
      for (QAction* entry : bar->actions()) {
        visit(entry->menu(), walkText(entry->text()));
      }
    }
    // The ribbon's and the panels' menus (a button's drop-down).
    for (QMenu* menu : top->findChildren<QMenu*>()) {
      visit(menu, menu->objectName());
    }
    qDebug().noquote() << QStringLiteral("Walk: %1 menus").arg(count);
    return true;
  }

  if (name == QLatin1String("walk-context-menus")) {
    // A context-menu event on each row the window's visible lists and trees
    // show, closed again before the next.
    int count = 0;
    for (QAbstractItemView* view : topWindow()->findChildren<QAbstractItemView*>()) {
      if (!view->isVisible() || view->model() == nullptr || view->contextMenuPolicy() == Qt::NoContextMenu) {
        continue;
      }
      QList<QModelIndex> rows;
      std::function<void(const QModelIndex&)> collect = [&](const QModelIndex& parent) {
        QAbstractItemModel* model = view->model();
        for (int row = 0; row < model->rowCount(parent); ++row) {
          const QModelIndex index = model->index(row, 0, parent);
          rows.append(index);
          collect(index);
        }
      };
      collect(QModelIndex());
      const QPointer<QAbstractItemView> guard(view);
      for (const QModelIndex& index : std::as_const(rows)) {
        const QPersistentModelIndex kept(index);
        ++count;
        queue([this, guard, kept, line] {
          if (!guard || !kept.isValid()) {
            return;
          }
          guard->scrollTo(kept);
          const QRect rect = guard->visualRect(kept);
          if (!rect.isValid() || !guard->viewport()->rect().intersects(rect)) {
            return; // not in view: no menu, so nothing to wait for (mitcad#7042)
          }
          const QPoint local(rect.left() + std::min(rect.width() / 2, 40), rect.center().y());
          qDebug().noquote() << QStringLiteral("Walk: context menu of %1 row '%2'")
                                    .arg(guard->objectName(), kept.data().toString());
          guard->setCurrentIndex(kept);
          QContextMenuEvent event(QContextMenuEvent::Mouse, local, guard->viewport()->mapToGlobal(local));
          // The closing queued first: a menu may run its event loop inside
          // the event, as a dialog does inside a command (walkNext).
          WalkWait wait;
          wait.line = line;
          wait.startLines = lineCount();
          m_micro.push_front([this, wait] { walkClose(wait); });
          QCoreApplication::sendEvent(guard->viewport(), &event);
        });
      }
    }
    qDebug().noquote() << QStringLiteral("Walk: %1 rows").arg(count);
    return true;
  }

  // walk-commands <regex> [exclude]: each command whose id matches (and not
  // the exclusion), in the order of their ids, started as its button would
  // and closed again (its panel cancelled, its dialogs and windows closed).
  const QRegularExpression include(a.at(0));
  const QRegularExpression exclude(a.size() > 1 ? a.at(1) : QStringLiteral("(?!)"));
  if (!include.isValid() || !exclude.isValid()) {
    fail(line, QStringLiteral("walk-commands <regex> [exclude]: bad regular expression"));
    return true;
  }
  QList<QAction*> actions;
  QSet<QString> ids;
  for (QAction* action : window->findChildren<QAction*>()) {
    const QString object = action->objectName();
    if (!object.startsWith(QLatin1String("command_"))) {
      continue;
    }
    const QString id = object.mid(8);
    if (ids.contains(id) || !include.match(id).hasMatch() || exclude.match(id).hasMatch()) {
      continue;
    }
    ids.insert(id);
    actions.append(action);
  }
  std::sort(actions.begin(), actions.end(),
            [](const QAction* x, const QAction* y) { return x->objectName() < y->objectName(); });
  QList<QPointer<QAction>> walked;
  for (QAction* action : std::as_const(actions)) {
    walked.append(action);
  }
  m_walkTimes.clear();
  queue([this, walked, line] { walkNext(walked, 0, line); });
  qDebug().noquote() << QStringLiteral("Walk: %1 commands").arg(actions.size());
  return true;
}

// The walk's next command from `index` on. The disabled ones on the way are
// only named: nothing started, so nothing to wait for or close, not even a
// tick each (mitcad#5989, mitcad#7042: two hundred of them, 4 s). Whether a
// command is enabled is asked at its turn, after the commands before it.
void TestDriver::walkNext(const QList<QPointer<QAction>>& actions, qsizetype index, int line) {
  for (; index < actions.size(); ++index) {
    QAction* action = actions.at(index);
    if (action == nullptr) {
      continue;
    }
    const QString id = action->objectName().mid(8);
    if (!action->isEnabled()) {
      qDebug().noquote() << QStringLiteral("Walk: command %1 (disabled)").arg(id);
      continue;
    }
    qDebug().noquote() << QStringLiteral("Walk: command %1").arg(id);
    m_micro.push_front([this, actions, index, line] { walkNext(actions, index + 1, line); });
    // The closing queued before the command starts, as the next micro-event:
    // a command that opens a modal dialog runs its event loop inside
    // trigger(), and the driver's ticks in that loop take the closing from
    // the queue's front. The log's lines from here on are the command's
    // reaction.
    WalkWait wait;
    wait.line = line;
    wait.item = id;
    wait.startLines = lineCount();
    wait.begun = m_clock.elapsed();
    m_micro.push_front([this, wait] { walkClose(wait); });
    action->trigger();
    return;
  }
  if (m_walkTimes.isEmpty()) {
    return; // no command was started
  }
  // Which commands the time went to, on the step's slow line.
  std::stable_sort(m_walkTimes.begin(), m_walkTimes.end(),
                   [](const auto& x, const auto& y) { return x.first > y.first; });
  QStringList slowest;
  for (const auto& [ms, id] : std::as_const(m_walkTimes)) {
    if (slowest.size() == kWalkSlowest) {
      break;
    }
    slowest << QStringLiteral("%1 %2 ms").arg(id).arg(ms);
  }
  noteStep(QStringLiteral(" (%1 commands started; the slowest: %2)")
               .arg(QString::number(m_walkTimes.size()), slowest.join(QStringLiteral(", "))));
  m_walkTimes.clear();
  // A last look with the whole settling time: what a command showed only
  // after the walk had gone on does not stay open for the steps after it.
  WalkWait last;
  last.line = line;
  last.startLines = std::numeric_limits<int>::max();
  m_micro.push_front([this, last] { walkClose(last); });
}

// One step of closing what the walk opened, queued again in front of the
// rest until nothing is left: a popup, a modal dialog, a window opened since
// the walk began, the message history, the command's panel (Esc). It waits
// while the model computes, until the walked item has had its time
// (walkSettled) and, after each close, kWalkAfterCloseMs. The walk's step
// fails when the command open before the walk (a sketch) has ended: Esc
// cannot bring it back, and every command after it would wait until its own
// time is out (mitcad#2261).
void TestDriver::walkClose(WalkWait wait) {
  const qint64 now = m_clock.elapsed();
  if (wait.since < 0) {
    // The first look, after trigger() returned or in the dialog's loop, or
    // the first one after a close.
    wait.since = now;
    if (wait.until < 0) {
      wait.until = now + kWalkCloseMs;
      if (!wait.item.isEmpty()) {
        StepTimings::add(QStringLiteral("starting the walked commands"), now - wait.begun);
      }
    }
  }
  if (const int count = lineCount(); count != wait.seenLines) {
    wait.seenLines = count;
    wait.quietSince = now;
  }
  const auto again = [this, &wait] { m_micro.push_front([this, wait] { walkClose(wait); }); };
  const auto ended = [this, &wait, now] {
    if (!wait.item.isEmpty()) {
      m_walkTimes.append({now - wait.begun, wait.item});
    }
  };
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  // Whether the walked item shows something the walk closes.
  const auto shows = [this, window] {
    if (QApplication::activePopupWidget() != nullptr || QApplication::activeModalWidget() != nullptr) {
      return true;
    }
    for (QWidget* top : QApplication::topLevelWidgets()) {
      if (top->isVisible() && closable(top) && !m_walkKeep.contains(top)) {
        return true;
      }
    }
    if (window == nullptr) {
      return false;
    }
    if (window->activeCommandName() != m_walkCommand) {
      return true;
    }
    const QList<MessageHistory*> histories = window->findChildren<MessageHistory*>();
    return std::any_of(histories.cbegin(), histories.cend(),
                       [](const MessageHistory* history) { return history->isVisible(); });
  };
  if (now > wait.until) {
    if (window != nullptr && !m_walkCommand.isEmpty() && window->activeCommandName().isEmpty()) {
      fail(wait.line, QStringLiteral("walk: '%1', open before the walk, was left by the last command walked; "
                                     "exclude that command")
                          .arg(m_walkCommand));
      return;
    }
    const QWidget* modal = QApplication::activeModalWidget();
    qWarning().noquote() << QStringLiteral("TestDriver: walk: not closed in time (%1)")
                                .arg(modal != nullptr ? modal->windowTitle() : QStringLiteral("no dialog"));
    noteStep(QStringLiteral(" (walk: not closed in time: reached its limit)"));
    ended();
    return;
  }
  if (computing()) {
    wait.computed = now;
    again();
    return;
  }
  if (wait.computed >= 0 && now - wait.computed < kWalkAfterCloseMs) {
    again();
    return;
  }
  const qint64 since = now - wait.since;
  if (wait.closing ? since < kWalkAfterCloseMs
                   : since < kWalkSettleMs &&
                         !walkSettled(shows(), wait.seenLines > wait.startLines, since, now - wait.quietSince)) {
    again();
    return;
  }
  // The next look queued before the closing itself: a dialog that asks
  // before it closes runs its event loop inside it, and is then closed in
  // its turn.
  const auto lookAfter = [&wait, &again] {
    wait.closing = true;
    wait.since = -1;
    again();
  };
  if (QWidget* popup = QApplication::activePopupWidget()) {
    lookAfter();
    popup->close();
    return;
  }
  if (QWidget* modal = QApplication::activeModalWidget()) {
    qDebug().noquote() << QStringLiteral("Walk: closes the dialog '%1'").arg(modal->windowTitle());
    lookAfter();
    if (auto* dialog = qobject_cast<QDialog*>(modal)) {
      dialog->reject();
    } else {
      modal->close();
    }
    return;
  }
  for (QWidget* top : QApplication::topLevelWidgets()) {
    if (top->isVisible() && closable(top) && !m_walkKeep.contains(top)) {
      qDebug().noquote() << QStringLiteral("Walk: closes the window '%1'").arg(top->windowTitle());
      lookAfter();
      top->close();
      return;
    }
  }
  // View > Message History (mitcad#2864) opens over the view inside the
  // window, neither a popup window nor a dialog: it stays until a click
  // elsewhere or Esc while it has the focus, and a later click on the view
  // where it lies would land on its rows (mitcad#2939).
  if (window != nullptr) {
    for (MessageHistory* history : window->findChildren<MessageHistory*>()) {
      if (history->isVisible()) {
        qDebug().noquote() << QStringLiteral("Walk: closes the message history");
        lookAfter();
        history->dismiss();
        return;
      }
    }
  }
  if (window != nullptr && window->activeCommandName() != m_walkCommand) {
    // Esc as the user cancels a command; once more every kWalkEscapeAgainMs
    // until it ends.
    if (wait.escaped >= 0 && now - wait.escaped < kWalkEscapeAgainMs) {
      again();
      return;
    }
    wait.escaped = now;
    lookAfter();
    KeyPress escape;
    escape.key = Qt::Key_Escape;
    sendKey(escape);
    return;
  }
  ended();
}

// This file's steps (mitcad#2173): their specs, run by its run function before the others.
namespace {

const TestDriver::StepSpec kStepSpecs[] = {
    // The interface walked (mitcad#1473, TestDriverWalk.cpp).
    {"walk-commands", 1, 2, TestDriver::kInputOfMain},
    {"walk-menus", 0, 0, TestDriver::kInputOfMain},
    {"walk-context-menus", 0, 0, TestDriver::kInputOfMain},
};

} // namespace

const TestDriver::StepArea TestDriver::kWalkSteps{
    kStepSpecs, std::size(kStepSpecs), nullptr};

} // namespace mitcad
