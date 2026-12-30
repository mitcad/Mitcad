// SPDX-License-Identifier: MIT
#include "MessageMenu.hpp"

#include <QAction>
#include <QClipboard>
#include <QCoreApplication>
#include <QGuiApplication>
#include <QKeySequence>
#include <QMenu>
#include <QStringList>
#include <QtLogging>

#include "Dialogs.hpp"
#include "Icons.hpp"
#include "MessageText.hpp"

namespace mitcad {
namespace {

// The text itself stays out of the log, which has the message already.
void copyText(const QString& what, const QString& text) {
  QGuiApplication::clipboard()->setText(text);
  qDebug().noquote() << QStringLiteral("%1: %2 characters").arg(what).arg(text.size());
}

} // namespace

void copyMessage(const MessageEntry& entry) { copyText(QStringLiteral("Message copied"), messageWholeText(entry)); }

bool execMessageMenu(QWidget* owner, const QPoint& position, const MessageMenu& shown) {
  QMenu menu(owner);
  menu.setObjectName(QStringLiteral("messageMenu"));
  QAction* copy = nullptr;
  QAction* copyAll = nullptr;
  QAction* copyPath = nullptr;
  QAction* whole = nullptr;
  if (shown.message) {
    copy = menu.addAction(themeIcon(QStringLiteral("copy")), QCoreApplication::translate("MessageMenu", "Copy Message"));
    if (shown.copyKey) {
      // Shown only: the history takes the key itself.
      copy->setShortcut(QKeySequence(QKeySequence::Copy));
      copy->setShortcutContext(Qt::WidgetShortcut);
      copy->setShortcutVisibleInContextMenu(true);
    }
  }
  if (!shown.all.empty()) {
    copyAll = menu.addAction(QCoreApplication::translate("MessageMenu", "Copy All Messages"));
  }
  if (shown.message && !shown.message->files.isEmpty()) {
    copyPath = menu.addAction(shown.message->files.size() == 1
                                  ? QCoreApplication::translate("MessageMenu", "Copy File Path")
                                  : QCoreApplication::translate("MessageMenu", "Copy File Paths"));
  }
  if (shown.message && shown.foldable) {
    menu.addSeparator();
    whole = menu.addAction(QCoreApplication::translate("MessageMenu", "Show Whole Message"));
    whole->setCheckable(true);
    whole->setChecked(shown.whole);
  }
  if (menu.isEmpty()) {
    return false;
  }
  QStringList entries;
  for (const QAction* action : menu.actions()) {
    if (!action->isSeparator()) {
      entries << action->text();
    }
  }
  qDebug().noquote() << QStringLiteral("Message menu: %1").arg(entries.join(QStringLiteral(" | ")));
  const QAction* chosen = execMenu(&menu, position);
  if (chosen == nullptr) {
    return false;
  }
  if (chosen == copy) {
    copyMessage(*shown.message);
  } else if (chosen == copyAll) {
    copyText(QStringLiteral("%1 messages copied").arg(shown.all.size()), messagesText(shown.all));
  } else if (chosen == copyPath) {
    copyText(QStringLiteral("Message file path copied"), messageFilesText(*shown.message));
  }
  return chosen == whole;
}

} // namespace mitcad
