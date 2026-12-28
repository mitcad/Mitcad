// SPDX-License-Identifier: MIT
#include "ToolTargets.hpp"

#include <QAction>
#include <QCoreApplication>
#include <QMenu>

namespace mitcad::cammachines {
namespace {

// The texts are the two windows' own.
struct Table {
  Q_DECLARE_TR_FUNCTIONS(mitcad::CamMachinesDialog)
};
struct Library {
  Q_DECLARE_TR_FUNCTIONS(mitcad::CamToolLibraryDialog)
};

// A name's own & is no key of the menu's.
QString shown(QString text) { return text.replace(QLatin1Char('&'), QStringLiteral("&&")); }

QString copyText(ToolPlaceKind kind) {
  switch (kind) {
  case ToolPlaceKind::Here:
    //: A menu entry; %1 is a machine: Copy to Router 2 (grbl)
    return Table::tr("Copy to %1");
  case ToolPlaceKind::Design:
    return Table::tr("Copy to %1 in This Design");
  case ToolPlaceKind::MyLibrary:
    return Table::tr("Copy to %1 in My Library");
  case ToolPlaceKind::ProjectLibrary:
    return Table::tr("Copy to %1 in This Project's Library");
  }
  return {};
}

QString moveText(ToolPlaceKind kind) {
  switch (kind) {
  case ToolPlaceKind::Here:
    //: A menu entry; %1 is a machine: Move to Router 2 (grbl)
    return Table::tr("Move to %1");
  case ToolPlaceKind::Design:
    return Table::tr("Move to %1 in This Design");
  case ToolPlaceKind::MyLibrary:
    return Table::tr("Move to %1 in My Library");
  case ToolPlaceKind::ProjectLibrary:
    return Table::tr("Move to %1 in This Project's Library");
  }
  return {};
}

// A place's only machine in the submenu.
QString machineText(ToolPlaceKind kind) {
  switch (kind) {
  case ToolPlaceKind::Here:
    return QStringLiteral("%1");
  case ToolPlaceKind::Design:
    //: A machine in a menu's list; %1 is its name: Router 2 (grbl) in This Design
    return Table::tr("%1 in This Design");
  case ToolPlaceKind::MyLibrary:
    return Table::tr("%1 in My Library");
  case ToolPlaceKind::ProjectLibrary:
    return Table::tr("%1 in This Project's Library");
  }
  return {};
}

QAction* disabledEntry(QMenu& menu, const QString& text, const QString& reason) {
  QAction* entry = menu.addAction(text);
  entry->setEnabled(false);
  entry->setToolTip(reason);
  menu.setToolTipsVisible(true);
  return entry;
}

} // namespace

QAction* addToolTransfer(QMenu& menu, const QList<ToolPlace>& places, bool move, bool enabled,
                         const std::function<void(int, const QString&)>& transfer) {
  const QString title = move ? Table::tr("Move to Machine") : Table::tr("Copy to Machine");
  const auto add = [&transfer](QMenu& into, const QString& text, int place, const QString& id) {
    QAction* action = into.addAction(shown(text));
    QObject::connect(action, &QAction::triggered, action, [transfer, place, id] { transfer(place, id); });
    return action;
  };
  qsizetype count = 0;
  int only = 0; // the place of the one machine
  for (int i = 0; i < places.size(); ++i) {
    count += places.at(i).machines.size();
    if (!places.at(i).machines.isEmpty()) {
      only = i;
    }
  }
  if (count == 0) {
    return disabledEntry(menu, title, Table::tr("There is no other machine for the tools"));
  }
  if (count == 1) {
    const ToolPlace& place = places.at(only);
    const ToolTarget& machine = place.machines.constFirst();
    QAction* entry = add(menu, (move ? moveText(place.kind) : copyText(place.kind)).arg(machine.name), only, machine.id);
    entry->setEnabled(enabled);
    return entry;
  }
  QMenu* submenu = menu.addMenu(title);
  for (int i = 0; i < places.size(); ++i) {
    const ToolPlace& place = places.at(i);
    const bool here = place.kind == ToolPlaceKind::Here;
    if (!here) {
      submenu->addSeparator();
    }
    if (place.machines.isEmpty()) {
      //: A disabled line in a menu's list of machines; %1 is a library: My library: no machine
      submenu->addAction(here ? Table::tr("No other machine here") : Table::tr("%1: no machine").arg(place.label))
          ->setEnabled(false);
    } else if (here || place.machines.size() > 1) {
      QMenu* into = here ? submenu : submenu->addMenu(place.label);
      for (const ToolTarget& machine : place.machines) {
        add(*into, machine.name, i, machine.id);
      }
    } else {
      const ToolTarget& machine = place.machines.constFirst();
      add(*submenu, machineText(place.kind).arg(machine.name), i, machine.id);
    }
  }
  submenu->menuAction()->setEnabled(enabled);
  return submenu->menuAction();
}

QAction* addToolsToDesign(QMenu& menu, const QList<ToolTarget>& machines, bool enabled,
                          const std::function<void(const QString&)>& add) {
  if (machines.isEmpty()) {
    return disabledEntry(menu, Library::tr("Add to Design"), Library::tr("This design has no other machine"));
  }
  const auto entry = [&add](QMenu& into, const QString& text, const QString& id) {
    QAction* action = into.addAction(shown(text));
    QObject::connect(action, &QAction::triggered, action, [add, id] { add(id); });
    return action;
  };
  if (machines.size() == 1) {
    const ToolTarget& machine = machines.constFirst();
    //: A menu entry; %1 is a machine: Add to Router 2 in This Design
    QAction* only = entry(menu, Library::tr("Add to %1 in This Design").arg(machine.name), machine.id);
    only->setEnabled(enabled);
    return only;
  }
  QMenu* submenu = menu.addMenu(Library::tr("Add to Design"));
  for (const ToolTarget& machine : machines) {
    entry(*submenu, machine.name, machine.id);
  }
  submenu->menuAction()->setEnabled(enabled);
  return submenu->menuAction();
}

} // namespace mitcad::cammachines
