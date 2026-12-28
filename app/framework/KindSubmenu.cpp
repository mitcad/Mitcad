// SPDX-License-Identifier: MIT
#include "KindSubmenu.hpp"

#include <QAction>
#include <QMenu>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

void fill(QMenu& menu, const QList<QAction*>& actions, QStringList& entries) {
  for (QAction* action : actions) {
    menu.addAction(action);
    entries << action->text().remove(QLatin1Char('&'));
  }
}

void log(const QString& key, const QStringList& entries) {
  qDebug().noquote() << QStringLiteral("Context menu %1: %2").arg(key, entries.join(QStringLiteral(" | ")));
}

} // namespace

QString addKindSubmenu(QMenu& menu, const QString& title, const QString& key, const QString& moreTitle,
                       const QList<QAction*>& first, const QList<QAction*>& further) {
  const QList<QAction*> all = first + further;
  if (all.isEmpty()) {
    return {};
  }
  if (all.size() == 1) {
    QStringList entry;
    fill(menu, all, entry);
    return entry.constFirst();
  }
  QMenu* submenu = menu.addMenu(title);
  QStringList entries;
  fill(*submenu, first, entries);
  if (!first.isEmpty() && !further.isEmpty()) {
    submenu->addSeparator();
  }
  if (first.isEmpty() || further.size() < 2) {
    fill(*submenu, further, entries);
    log(key, entries);
    return title;
  }
  QMenu* more = submenu->addMenu(moreTitle);
  entries << moreTitle;
  QStringList moreEntries;
  fill(*more, further, moreEntries);
  log(key, entries);
  log(key + QStringLiteral(" More"), moreEntries);
  return title;
}

} // namespace mitcad
