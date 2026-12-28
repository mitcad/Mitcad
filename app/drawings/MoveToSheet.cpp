// SPDX-License-Identifier: MIT
#include "MoveToSheet.hpp"

#include <QAction>
#include <QCoreApplication>
#include <QMenu>
#include <QObject>
#include <QtLogging>

namespace mitcad::drawings {

QString addMoveToSheet(QMenu& menu, const QStringList& sheets, const QList<int>& on,
                       const std::function<void(int)>& move) {
  QList<int> others;
  QStringList names;
  for (int i = 0; i < static_cast<int>(sheets.size()); ++i) {
    if (on.count(i) < on.size()) {
      others << i;
      names << sheets.at(i);
    }
  }
  if (others.isEmpty()) {
    return {};
  }
  // An entry's text: a sheet name's own & is no key of the menu's.
  const auto shown = [](QString text) { return text.replace(QLatin1Char('&'), QStringLiteral("&&")); };
  QString entry;
  if (others.size() == 1) {
    // One other sheet: no submenu of one entry (mitcad#7262).
    //: A menu entry; %1 is the name of the drawing's other sheet: Move to Sheet2
    entry = QCoreApplication::translate("mitcad::drawings::MoveToSheet", "Move to %1").arg(names.constFirst());
    const int sheet = others.constFirst();
    QObject::connect(menu.addAction(shown(entry)), &QAction::triggered, &menu, [move, sheet] { move(sheet); });
  } else {
    entry = QCoreApplication::translate("mitcad::drawings::MoveToSheet", "Move to Sheet");
    QMenu* submenu = menu.addMenu(entry);
    for (const int sheet : others) {
      QObject::connect(submenu->addAction(shown(sheets.at(sheet))), &QAction::triggered, submenu,
                       [move, sheet] { move(sheet); });
    }
  }
  qDebug().noquote() << QStringLiteral("Move to Sheet: %1").arg(names.join(QStringLiteral(" | ")));
  return entry;
}

} // namespace mitcad::drawings
