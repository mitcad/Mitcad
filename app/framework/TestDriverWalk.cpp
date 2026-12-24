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

namespace mitcad {
namespace {

// How long the walk waits for one command's computation and windows to end.
constexpr qint64 kWalkCloseMs = 20000;
// How long a command has to show what it opens (a window shown once its
// list is read) before the walk closes it, unless it has shown it sooner
// (below).
constexpr qint64 kWalkSettleMs = 400;
// A command or context menu that has reacted (logged a line or shown a
// panel, popup, dialog or window) is closed once this long has passed since
// it was started and the log has been quiet for kWalkQuietMs (mitcad#5989:
// the fixed settle was most of each walked command's half second, about
// half of each walk part's time); one that does nothing visible, as a
// window shown later once its list is read, keeps the whole kWalkSettleMs.
constexpr qint64 kWalkShownMs = 150;
constexpr qint64 kWalkQuietMs = 100;
// How long the walk looks again after it closed something (a popup, a
// dialog, a window, the message history) or pressed Esc (mitcad#5989): what
// that sets going (a dialog closing, a command ending, the next dialog
// opening) has this long, as it had at the walk's former tick of 100 ms,
// while a wait with nothing to close runs at the driver's own tick.
constexpr qint64 kWalkAfterCloseMs = 100;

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
        queue([guard, kept] {
          if (!guard || !kept.isValid()) {
            return;
          }
          guard->scrollTo(kept);
          const QRect rect = guard->visualRect(kept);
          if (!rect.isValid() || !guard->viewport()->rect().intersects(rect)) {
            return;
          }
          const QPoint local(rect.left() + std::min(rect.width() / 2, 40), rect.center().y());
          qDebug().noquote() << QStringLiteral("Walk: context menu of %1 row '%2'")
                                    .arg(guard->objectName(), kept.data().toString());
          guard->setCurrentIndex(kept);
          QContextMenuEvent event(QContextMenuEvent::Mouse, local, guard->viewport()->mapToGlobal(local));
          QCoreApplication::sendEvent(guard->viewport(), &event);
        });
        queue([this, line] {
          walkClose(m_clock.elapsed() + kWalkSettleMs, m_clock.elapsed() + kWalkCloseMs, line, lineCount());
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
  for (QAction* action : std::as_const(actions)) {
    const QPointer<QAction> guard(action);
    const QString id = action->objectName().mid(8);
    queue([this, guard, id, line] {
      if (!guard) {
        return;
      }
      if (!guard->isEnabled()) {
        // Nothing started, so nothing to wait for or close (mitcad#5989:
        // the settle after each of the hundred or so commands off in the
        // walk's design took a fifth of a part's time).
        qDebug().noquote() << QStringLiteral("Walk: command %1 (disabled)").arg(id);
        return;
      }
      qDebug().noquote() << QStringLiteral("Walk: command %1").arg(id);
      // The closing queued first, as the next micro-event: a command that
      // opens a modal dialog runs its event loop inside trigger(), and the
      // driver's ticks in that loop take the closing from the queue's front.
      // The log's lines from here on are the command's reaction.
      // The times from the closing's first turn, after trigger() returned or
      // in the dialog's loop, as before.
      const int lines = lineCount();
      m_micro.push_front([this, line, lines] {
        walkClose(m_clock.elapsed() + kWalkSettleMs, m_clock.elapsed() + kWalkCloseMs, line, lines);
      });
      guard->trigger();
    });
  }
  qDebug().noquote() << QStringLiteral("Walk: %1 commands").arg(actions.size());
  return true;
}

// One step of closing what the walk opened, queued again in front of the
// rest until nothing is left: a popup, a modal dialog, a window opened since
// the walk began, the message history, the command's panel (Esc); waits while the model computes,
// and from the start until notBefore, or, for the walked item's first wait
// (startLines), until it has reacted and the log is quiet (kWalkShownMs,
// kWalkQuietMs). The walk's step (line) fails when the
// command open before the walk (a sketch) has ended: Esc cannot bring it
// back, and every command after it would wait until its own time is out
// (mitcad#2261).
void TestDriver::walkClose(qint64 notBefore, qint64 until, int line, int startLines, int seenLines,
                           qint64 quietSince) {
  const qint64 now = m_clock.elapsed();
  // The log's lines followed while the walked item settles: since when no
  // line came.
  int seen = seenLines;
  qint64 quiet = quietSince;
  if (startLines >= 0) {
    const int count = lineCount();
    if (count != seen) {
      seen = count;
      quiet = now;
    }
  }
  const auto again = [this, notBefore, until, line, startLines, seen, quiet] {
    m_micro.push_front([this, notBefore, until, line, startLines, seen, quiet] {
      walkClose(notBefore, until, line, startLines, seen, quiet);
    });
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
    const QList<MessageHistory*> histories = window->findChildren<MessageHistory*>();
    return window->activeCommandName() != m_walkCommand ||
           std::any_of(histories.cbegin(), histories.cend(),
                       [](const MessageHistory* history) { return history->isVisible(); });
  };
  if (now > until) {
    if (window != nullptr && !m_walkCommand.isEmpty() && window->activeCommandName().isEmpty()) {
      fail(line, QStringLiteral("walk: '%1', open before the walk, was left by the last command walked; "
                                "exclude that command")
                     .arg(m_walkCommand));
      return;
    }
    const QWidget* modal = QApplication::activeModalWidget();
    qWarning().noquote() << QStringLiteral("TestDriver: walk: not closed in time (%1)")
                                .arg(modal != nullptr ? modal->windowTitle() : QStringLiteral("no dialog"));
    noteStep(QStringLiteral(" (walk: not closed in time: reached its limit)"));
    return;
  }
  if (computing()) {
    again();
    return;
  }
  if (now < notBefore) {
    // Settled sooner (kWalkShownMs): it reacted, kWalkShownMs have passed
    // since the closing's first turn (notBefore less kWalkSettleMs) and the
    // log has been quiet since. A wait after a close (startLines -1) waits
    // its time out.
    const bool reacted = startLines >= 0 && (seen > startLines || shows());
    if (!reacted || now - (notBefore - kWalkSettleMs) < kWalkShownMs || now - quiet < kWalkQuietMs) {
      again();
      return;
    }
    notBefore = now;
  }
  // Again after something was closed or Esc pressed: not before what that
  // set going had kWalkAfterCloseMs.
  const auto afterClose = [this, notBefore, until, line] {
    const qint64 next = std::max(notBefore, m_clock.elapsed() + kWalkAfterCloseMs);
    m_micro.push_front([this, next, until, line] { walkClose(next, until, line); });
  };
  if (QWidget* popup = QApplication::activePopupWidget()) {
    popup->close();
    afterClose();
    return;
  }
  if (QWidget* modal = QApplication::activeModalWidget()) {
    qDebug().noquote() << QStringLiteral("Walk: closes the dialog '%1'").arg(modal->windowTitle());
    if (auto* dialog = qobject_cast<QDialog*>(modal)) {
      dialog->reject();
    } else {
      modal->close();
    }
    afterClose();
    return;
  }
  for (QWidget* top : QApplication::topLevelWidgets()) {
    if (top->isVisible() && closable(top) && !m_walkKeep.contains(top)) {
      qDebug().noquote() << QStringLiteral("Walk: closes the window '%1'").arg(top->windowTitle());
      top->close();
      afterClose();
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
        history->dismiss();
        afterClose();
        return;
      }
    }
  }
  if (window != nullptr && window->activeCommandName() != m_walkCommand) {
    // Esc as the user cancels a command; once more every kWalkAfterCloseMs
    // until it ends.
    KeyPress escape;
    escape.key = Qt::Key_Escape;
    sendKey(escape);
    afterClose();
  }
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
