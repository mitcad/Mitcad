// SPDX-License-Identifier: MIT
#include "framework/DockLayoutTransfer.hpp"

#include <QAction>
#include <QDockWidget>
#include <QMainWindow>
#include <QMetaType>
#include <QRect>
#include <QSettings>
#include <QVariant>

#include <algorithm>
#include <utility>
#include <vector>

namespace mitcad {
namespace {

constexpr const char* kGroup = "dockLayout";
// A place past any real one: after the other panels of its side.
constexpr int kLastPosition = 1000;

QString key(const QString& dock, const char* name) {
  return QStringLiteral("%1/%2/%3").arg(QLatin1String(kGroup), dock, QLatin1String(name));
}

// The order the sides are placed in, and within a side by place, then in
// the known panels' order.
int areaRank(Qt::DockWidgetArea area) {
  switch (area) {
  case Qt::LeftDockWidgetArea:
    return 0;
  case Qt::RightDockWidgetArea:
    return 1;
  case Qt::TopDockWidgetArea:
    return 2;
  case Qt::BottomDockWidgetArea:
    return 3;
  default:
    return 4;
  }
}

void sortDocks(QList<PortableDock>& docks) {
  const QStringList& known = portableDockNames();
  std::stable_sort(docks.begin(), docks.end(), [&known](const PortableDock& a, const PortableDock& b) {
    if (areaRank(a.area) != areaRank(b.area)) {
      return areaRank(a.area) < areaRank(b.area);
    }
    if (a.position != b.position) {
      return a.position < b.position;
    }
    return known.indexOf(a.name) < known.indexOf(b.name);
  });
}

// "true"/"false" as a setting holds them: a flag, or its text (an INI file
// or the registry); `ok` false (and true returned) for anything else.
bool flagOf(const QVariant& value, bool* ok) {
  *ok = true;
  if (value.typeId() == QMetaType::Bool) {
    return value.toBool();
  }
  const QString text = value.toString().trimmed().toLower();
  if (text == QLatin1String("true") || text == QLatin1String("1")) {
    return true;
  }
  if (text == QLatin1String("false") || text == QLatin1String("0")) {
    return false;
  }
  *ok = false;
  return true;
}

} // namespace

const QStringList& portableDockNames() {
  static const QStringList names = {
      QStringLiteral("browserDock"),       QStringLiteral("commandDock"),
      QStringLiteral("timelineDock"),      QStringLiteral("projectsDock"),
      QStringLiteral("configurationDock"), QStringLiteral("favoriteParametersDock"),
      QStringLiteral("chatDock"),          QStringLiteral("cloudLinkDock"),
  };
  return names;
}

const PortableDock* PortableDockLayout::find(const QString& name) const {
  for (const PortableDock& dock : docks) {
    if (dock.name == name) {
      return &dock;
    }
  }
  return nullptr;
}

Qt::DockWidgetArea portableDockArea(const QString& text) {
  const QString side = text.trimmed().toLower();
  if (side == QLatin1String("left")) {
    return Qt::LeftDockWidgetArea;
  }
  if (side == QLatin1String("right")) {
    return Qt::RightDockWidgetArea;
  }
  if (side == QLatin1String("top")) {
    return Qt::TopDockWidgetArea;
  }
  if (side == QLatin1String("bottom")) {
    return Qt::BottomDockWidgetArea;
  }
  return Qt::NoDockWidgetArea;
}

QString portableDockAreaText(Qt::DockWidgetArea area) {
  switch (area) {
  case Qt::LeftDockWidgetArea:
    return QStringLiteral("left");
  case Qt::RightDockWidgetArea:
    return QStringLiteral("right");
  case Qt::TopDockWidgetArea:
    return QStringLiteral("top");
  case Qt::BottomDockWidgetArea:
    return QStringLiteral("bottom");
  default:
    return QString();
  }
}

PortableDockLayout savedPortableDockLayout(const QSettings& settings) {
  PortableDockLayout layout;
  for (const QString& name : portableDockNames()) {
    const Qt::DockWidgetArea area = portableDockArea(settings.value(key(name, "area")).toString());
    if (area == Qt::NoDockWidgetArea) {
      continue;
    }
    PortableDock dock;
    dock.name = name;
    dock.area = area;
    bool ok = false;
    const int position = settings.value(key(name, "position")).toString().trimmed().toInt(&ok);
    dock.position = ok && position >= 0 ? std::min(position, kLastPosition) : kLastPosition;
    if (settings.contains(key(name, "shown"))) {
      dock.shown = flagOf(settings.value(key(name, "shown")), &ok);
    }
    layout.docks.append(dock);
  }
  sortDocks(layout.docks);
  return layout;
}

void savePortableDockLayout(QSettings& settings, const PortableDockLayout& layout) {
  settings.remove(QLatin1String(kGroup));
  for (const PortableDock& dock : layout.docks) {
    const QString side = portableDockAreaText(dock.area);
    if (side.isEmpty() || !portableDockNames().contains(dock.name)) {
      continue;
    }
    settings.setValue(key(dock.name, "area"), side);
    settings.setValue(key(dock.name, "position"), dock.position);
    settings.setValue(key(dock.name, "shown"), dock.shown);
  }
}

PortableDockLayout portableDockLayoutOf(const QMainWindow& window, const QStringList& leftOut,
                                        const QStringList& shownOutside,
                                        const QHash<QString, Qt::DockWidgetArea>& defaultAreas) {
  struct Taken {
    PortableDock dock;
    bool floating = false;
    QRect geometry;
  };
  std::vector<Taken> taken;
  for (const QString& name : portableDockNames()) {
    auto* dock = window.findChild<QDockWidget*>(name, Qt::FindDirectChildrenOnly);
    if (dock == nullptr || leftOut.contains(name)) {
      continue;
    }
    Taken entry;
    entry.dock.name = name;
    entry.floating = dock->isFloating();
    entry.geometry = dock->geometry();
    // A floating dock's place on its screen is not carried: the side it
    // docks back to, else its own.
    Qt::DockWidgetArea area = window.dockWidgetArea(dock);
    if (portableDockAreaText(area).isEmpty()) {
      area = defaultAreas.value(name, Qt::NoDockWidgetArea);
    }
    if (portableDockAreaText(area).isEmpty()) {
      area = Qt::LeftDockWidgetArea;
    }
    entry.dock.area = area;
    entry.dock.shown = !dock->isHidden() || shownOutside.contains(name);
    taken.push_back(std::move(entry));
  }
  // Within a side, docked panels in the order they sit (down the side
  // columns, across the top and bottom rows), floating ones after them.
  std::stable_sort(taken.begin(), taken.end(), [](const Taken& a, const Taken& b) {
    if (areaRank(a.dock.area) != areaRank(b.dock.area)) {
      return areaRank(a.dock.area) < areaRank(b.dock.area);
    }
    if (a.floating != b.floating) {
      return !a.floating;
    }
    if (a.floating) {
      return false;
    }
    const bool column = a.dock.area == Qt::LeftDockWidgetArea || a.dock.area == Qt::RightDockWidgetArea;
    const std::pair<int, int> at = column ? std::make_pair(a.geometry.y(), a.geometry.x())
                                          : std::make_pair(a.geometry.x(), a.geometry.y());
    const std::pair<int, int> bt = column ? std::make_pair(b.geometry.y(), b.geometry.x())
                                          : std::make_pair(b.geometry.x(), b.geometry.y());
    return at < bt;
  });
  PortableDockLayout layout;
  Qt::DockWidgetArea side = Qt::NoDockWidgetArea;
  int position = 0;
  for (Taken& entry : taken) {
    if (entry.dock.area != side) {
      side = entry.dock.area;
      position = 0;
    }
    entry.dock.position = position++;
    layout.docks.append(entry.dock);
  }
  return layout;
}

PortableDockRestore applyPortableDockLayout(QMainWindow& window, const PortableDockLayout& layout,
                                            const QStringList& leftOut) {
  PortableDockRestore result;
  QList<PortableDock> docks = layout.docks;
  sortDocks(docks);
  for (const PortableDock& entry : std::as_const(docks)) {
    auto* dock = window.findChild<QDockWidget*>(entry.name, Qt::FindDirectChildrenOnly);
    if (dock == nullptr || leftOut.contains(entry.name) || portableDockAreaText(entry.area).isEmpty() ||
        !portableDockNames().contains(entry.name)) {
      result.absent << entry.name;
      continue;
    }
    // The dock's own show and hide while it moves are no choice of the
    // user's (its menu entry's handlers do not run meanwhile).
    QAction* toggle = dock->toggleViewAction();
    const bool wasBlocked = toggle->blockSignals(true);
    if (dock->isFloating()) {
      dock->setFloating(false);
    }
    // Taken out and put back, in the arrangement's order: after the docks
    // placed at that side before it.
    window.removeDockWidget(dock);
    window.addDockWidget(entry.area, dock);
    dock->setVisible(entry.shown);
    toggle->blockSignals(wasBlocked);
    result.placed << QStringLiteral("%1 %2%3")
                         .arg(entry.name, portableDockAreaText(entry.area),
                              entry.shown ? QString() : QStringLiteral(" hidden"));
  }
  return result;
}

QString portableDockLayoutDescription(const PortableDockLayout& layout) {
  QStringList parts;
  for (const PortableDock& dock : layout.docks) {
    parts << QStringLiteral("%1 %2%3")
                 .arg(dock.name, portableDockAreaText(dock.area), dock.shown ? QString() : QStringLiteral(" hidden"));
  }
  return parts.join(QStringLiteral(", "));
}

} // namespace mitcad
