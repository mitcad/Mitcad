// SPDX-License-Identifier: MIT
#include "ParameterPathMenu.hpp"

#include <QAction>
#include <QCoreApplication>
#include <QMenu>

namespace mitcad {
namespace {

// The texts are Edit Parameters' own.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(mitcad::ParametersDialog)
};

// A name's own & is no key of the menu's.
QString shown(QString text) { return text.replace(QLatin1Char('&'), QStringLiteral("&&")); }

void add(QMenu& menu, const QIcon& icon, const QString& text, const std::function<void()>& run) {
  QAction* action = menu.addAction(icon, shown(text));
  QObject::connect(action, &QAction::triggered, action, [run] { run(); });
}

} // namespace

QStringList addPathNameEntries(QMenu& menu, const PathMenuName& name, const PathMenuIcons& icons) {
  QStringList entries;
  if (name.browser) {
    entries << Text::tr("Find in Browser");
    add(menu, icons.browser, entries.constLast(), name.browser);
  }
  if (name.timeline) {
    entries << Text::tr("Find in Timeline");
    add(menu, icons.timeline, entries.constLast(), name.timeline);
  }
  return entries;
}

QStringList addPathMenuEntries(QMenu& menu, const QList<PathMenuName>& names, const PathMenuIcons& icons) {
  QStringList entries;
  for (const PathMenuName& name : names) {
    if (name.browser && name.timeline) {
      QMenu* submenu = menu.addMenu(shown(name.name));
      for (const QString& entry : addPathNameEntries(*submenu, name, icons)) {
        entries << name.name + QStringLiteral(" ▸ ") + entry;
      }
    } else if (name.browser) {
      //: A menu entry; %1 is the name of a component, body, sketch or feature: Find Peg:1 in Browser
      entries << Text::tr("Find %1 in Browser").arg(name.name);
      add(menu, icons.browser, entries.constLast(), name.browser);
    } else if (name.timeline) {
      //: A menu entry; %1 is the name of a component, body, sketch or feature: Find Peg:1 in Timeline
      entries << Text::tr("Find %1 in Timeline").arg(name.name);
      add(menu, icons.timeline, entries.constLast(), name.timeline);
    }
  }
  return entries;
}

} // namespace mitcad
