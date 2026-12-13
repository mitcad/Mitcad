// SPDX-License-Identifier: MIT
#include "framework/PanelLayouts.hpp"

#include "framework/DesignTags.hpp"

#include <QCoreApplication>
#include <QDockWidget>
#include <QMainWindow>
#include <QSettings>
#include <QUuid>
#include <QVariant>

#include <algorithm>
#include <cstdlib>
#include <utility>
#include <vector>

namespace mitcad {
namespace {

constexpr const char* kGroup = "panelLayouts";
constexpr const char* kDesignGroup = "designPanelLayouts";

QString orderKey() { return QStringLiteral("%1/order").arg(QLatin1String(kGroup)); }
QString defaultKey() { return QStringLiteral("%1/default").arg(QLatin1String(kGroup)); }
QString layoutGroup(const QString& id) { return QStringLiteral("%1/%2").arg(QLatin1String(kGroup), id); }
QString layoutKey(const QString& id, const char* name) {
  return QStringLiteral("%1/%2").arg(layoutGroup(id), QLatin1String(name));
}
QString designGroup(const QString& path) {
  return QStringLiteral("%1/%2").arg(QLatin1String(kDesignGroup), designSettingsKey(path));
}

QStringList orderOf(const QSettings& settings) { return settings.value(orderKey()).toStringList(); }

QString trimmedName(const QString& name) { return name.simplified(); }

bool near(int a, int b, int tolerance) { return std::abs(a - b) <= tolerance; }

bool nearRect(const QRect& a, const QRect& b, int tolerance) {
  return near(a.x(), b.x(), tolerance) && near(a.y(), b.y(), tolerance) && near(a.width(), b.width(), tolerance) &&
         near(a.height(), b.height(), tolerance);
}

} // namespace

DockShapes dockShapesOf(const QMainWindow& window, const QStringList& leftOut, const QStringList& shownOutside) {
  DockShapes shapes;
  struct Placed {
    QString name;
    QString area;
    int along = 0;
  };
  std::vector<Placed> placed;
  for (QDockWidget* dock : window.findChildren<QDockWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
    const QString name = dock->objectName();
    if (name.isEmpty() || leftOut.contains(name)) {
      continue;
    }
    DockShape shape;
    shape.area = dockAreaName(window, *dock);
    shape.shown = !dock->isHidden() || shownOutside.contains(name);
    if (dock->isFloating()) {
      shape.frame = dock->frameGeometry();
    } else if (shape.area == QLatin1String("left") || shape.area == QLatin1String("right")) {
      shape.depth = dock->width();
    } else if (shape.area == QLatin1String("top") || shape.area == QLatin1String("bottom")) {
      shape.depth = dock->height();
    }
    if (!shape.shown) {
      shape.depth = 0;
    }
    shapes.insert(name, shape);
    if (shape.shown && !dock->isFloating()) {
      const bool column = shape.area == QLatin1String("left") || shape.area == QLatin1String("right");
      // Down a column (then across, for columns side by side), across a row.
      const QRect at = dock->geometry();
      placed.push_back({name, shape.area, column ? at.y() * 4096 + at.x() : at.x() * 4096 + at.y()});
    }
  }
  std::stable_sort(placed.begin(), placed.end(), [](const Placed& a, const Placed& b) {
    if (a.area != b.area) {
      return a.area < b.area;
    }
    if (a.along != b.along) {
      return a.along < b.along;
    }
    return a.name < b.name;
  });
  QHash<QString, int> next;
  for (const Placed& dock : placed) {
    shapes[dock.name].order = next.value(dock.area, 0);
    next.insert(dock.area, shapes[dock.name].order + 1);
  }
  for (auto it = shapes.begin(); it != shapes.end(); ++it) {
    if (it->area == QLatin1String("floating") && it->shown) {
      it->order = 0;
    }
  }
  return shapes;
}

bool sameDockShapes(const DockShapes& a, const DockShapes& b, int tolerance) {
  for (auto it = a.cbegin(); it != a.cend(); ++it) {
    const auto other = b.constFind(it.key());
    if (other == b.cend()) {
      continue;
    }
    if (it->shown != other->shown || it->area != other->area) {
      return false;
    }
    if (!it->shown) {
      continue;
    }
    if (it->order != other->order) {
      return false;
    }
    if (it->area == QLatin1String("floating")) {
      if (!nearRect(it->frame, other->frame, tolerance)) {
        return false;
      }
    } else if (!near(it->depth, other->depth, tolerance)) {
      return false;
    }
  }
  return true;
}

bool floatingFrameCovered(const QRect& frame, const QList<QRect>& over) {
  if (!frame.isValid()) {
    return false;
  }
  for (const QRect& other : over) {
    const QRect shared = frame.intersected(other);
    if (!other.isValid() || shared.isEmpty()) {
      continue;
    }
    const qint64 smaller = std::min(qint64(frame.width()) * frame.height(), qint64(other.width()) * other.height());
    if (qint64(shared.width()) * shared.height() * 10 >= smaller) {
      return true;
    }
  }
  return false;
}

DockShownAgain dockShownAgain(bool floating, bool covered, bool tabShown) {
  // A docked panel goes with its window, which its tab shows or hides.
  if (!floating) {
    return DockShownAgain::Shown;
  }
  if (covered) {
    return DockShownAgain::Covered;
  }
  return tabShown ? DockShownAgain::Shown : DockShownAgain::WithTab;
}

QStringList dockShapesText(const DockShapes& shapes) {
  QStringList names = shapes.keys();
  names.sort();
  QStringList lines;
  for (const QString& name : std::as_const(names)) {
    const DockShape& shape = shapes[name];
    lines << QStringLiteral("%1|%2|%3|%4|%5|%6,%7,%8,%9")
                 .arg(name, shape.area)
                 .arg(shape.order)
                 .arg(shape.shown ? 1 : 0)
                 .arg(shape.depth)
                 .arg(shape.frame.x())
                 .arg(shape.frame.y())
                 .arg(shape.frame.width())
                 .arg(shape.frame.height());
  }
  return lines;
}

DockShapes dockShapesFromText(const QStringList& lines) {
  static const QStringList areas = {QStringLiteral("left"), QStringLiteral("right"), QStringLiteral("top"),
                                    QStringLiteral("bottom"), QStringLiteral("floating"), QStringLiteral("none")};
  DockShapes shapes;
  for (const QString& line : lines) {
    const QStringList parts = line.split(QLatin1Char('|'));
    if (parts.size() != 6 || parts.at(0).isEmpty() || !areas.contains(parts.at(1))) {
      continue;
    }
    bool orderOk = false;
    bool shownOk = false;
    bool depthOk = false;
    DockShape shape;
    shape.area = parts.at(1);
    shape.order = parts.at(2).toInt(&orderOk);
    const int shown = parts.at(3).toInt(&shownOk);
    shape.depth = parts.at(4).toInt(&depthOk);
    const QStringList frame = parts.at(5).split(QLatin1Char(','));
    if (!orderOk || !shownOk || (shown != 0 && shown != 1) || !depthOk || frame.size() != 4) {
      continue;
    }
    int values[4] = {0, 0, 0, 0};
    bool frameOk = true;
    for (int i = 0; i < 4; ++i) {
      bool ok = false;
      values[i] = frame.at(i).toInt(&ok);
      frameOk = frameOk && ok;
    }
    if (!frameOk) {
      continue;
    }
    shape.shown = shown == 1;
    shape.frame = QRect(values[0], values[1], values[2], values[3]);
    shapes.insert(parts.at(0), shape);
  }
  return shapes;
}

PanelLayout savedPanelLayout(const QSettings& settings, const QString& id) {
  PanelLayout layout;
  if (id.isEmpty() || !orderOf(settings).contains(id)) {
    return layout;
  }
  const QString name = settings.value(layoutKey(id, "name")).toString();
  KeptDockState kept = savedDockStateIn(settings, layoutGroup(id));
  if (name.isEmpty() || !kept.valid()) {
    return layout;
  }
  layout.id = id;
  layout.name = name;
  layout.kept = std::move(kept);
  layout.shapes = dockShapesFromText(settings.value(layoutKey(id, "shapes")).toStringList());
  return layout;
}

QList<PanelLayout> savedPanelLayouts(const QSettings& settings) {
  QList<PanelLayout> layouts;
  for (const QString& id : orderOf(settings)) {
    PanelLayout layout = savedPanelLayout(settings, id);
    if (layout.valid()) {
      layouts.append(std::move(layout));
    }
  }
  return layouts;
}

QString defaultPanelLayoutId(const QSettings& settings) {
  const QString id = settings.value(defaultKey()).toString();
  return savedPanelLayout(settings, id).valid() ? id : QString();
}

PanelLayout defaultPanelLayout(const QSettings& settings) {
  return savedPanelLayout(settings, settings.value(defaultKey()).toString());
}

QString uniquePanelLayoutName(const QSettings& settings, const QString& name, const QString& except) {
  QString base = trimmedName(name);
  if (base.isEmpty()) {
    base = QCoreApplication::translate("PanelLayouts", "Panel layout");
  }
  QStringList taken;
  for (const PanelLayout& layout : savedPanelLayouts(settings)) {
    if (layout.id != except) {
      taken << layout.name.toCaseFolded();
    }
  }
  QString unique = base;
  for (int number = 2; taken.contains(unique.toCaseFolded()); ++number) {
    unique = QStringLiteral("%1 %2").arg(base).arg(number);
  }
  return unique;
}

QString addPanelLayout(QSettings& settings, const QString& name, const KeptDockState& kept,
                       const DockShapes& shapes) {
  if (!kept.valid()) {
    return {};
  }
  const QString id = QUuid::createUuid().toString(QUuid::Id128);
  const QString unique = uniquePanelLayoutName(settings, name);
  QStringList order = orderOf(settings);
  order << id;
  settings.setValue(orderKey(), order);
  settings.setValue(layoutKey(id, "name"), unique);
  settings.setValue(layoutKey(id, "shapes"), dockShapesText(shapes));
  saveDockStateIn(settings, layoutGroup(id), kept);
  if (defaultPanelLayoutId(settings).isEmpty()) {
    settings.setValue(defaultKey(), id);
  }
  return id;
}

bool renamePanelLayout(QSettings& settings, const QString& id, const QString& name) {
  if (!savedPanelLayout(settings, id).valid() || trimmedName(name).isEmpty()) {
    return false;
  }
  settings.setValue(layoutKey(id, "name"), uniquePanelLayoutName(settings, name, id));
  return true;
}

bool removePanelLayout(QSettings& settings, const QString& id) {
  QStringList order = orderOf(settings);
  if (id.isEmpty() || !order.contains(id)) {
    return false;
  }
  order.removeAll(id);
  settings.setValue(orderKey(), order);
  settings.remove(layoutGroup(id));
  if (settings.value(defaultKey()).toString() == id) {
    settings.remove(defaultKey());
  }
  return true;
}

bool movePanelLayout(QSettings& settings, const QString& id, int delta) {
  QStringList order = orderOf(settings);
  const int from = order.indexOf(id);
  const int to = from + delta;
  if (from < 0 || delta == 0 || to < 0 || to >= order.size()) {
    return false;
  }
  order.move(from, to);
  settings.setValue(orderKey(), order);
  return true;
}

bool setDefaultPanelLayout(QSettings& settings, const QString& id) {
  if (id.isEmpty()) {
    settings.remove(defaultKey());
    return true;
  }
  if (!savedPanelLayout(settings, id).valid()) {
    return false;
  }
  settings.setValue(defaultKey(), id);
  return true;
}

QString panelLayoutsDescription(const QSettings& settings) {
  const QString chosen = defaultPanelLayoutId(settings);
  QStringList parts;
  for (const PanelLayout& layout : savedPanelLayouts(settings)) {
    parts << (layout.id == chosen ? QStringLiteral("'%1' (default)").arg(layout.name)
                                  : QStringLiteral("'%1'").arg(layout.name));
  }
  return parts.isEmpty() ? QStringLiteral("none") : parts.join(QStringLiteral(" | "));
}

DesignPanelLayout savedDesignPanelLayout(const QSettings& settings, const QString& path) {
  DesignPanelLayout layout;
  if (path.isEmpty()) {
    return layout;
  }
  const QString group = designGroup(path);
  layout.kept = savedDockStateIn(settings, group);
  layout.shapes = dockShapesFromText(settings.value(group + QStringLiteral("/shapes")).toStringList());
  return layout;
}

void saveDesignPanelLayout(QSettings& settings, const QString& path, const KeptDockState& kept,
                           const DockShapes& shapes) {
  if (path.isEmpty() || !kept.valid()) {
    return;
  }
  const QString group = designGroup(path);
  settings.setValue(group + QStringLiteral("/path"), path);
  settings.setValue(group + QStringLiteral("/shapes"), dockShapesText(shapes));
  saveDockStateIn(settings, group, kept);
}

void forgetDesignPanelLayout(QSettings& settings, const QString& path) {
  if (!path.isEmpty()) {
    settings.remove(designGroup(path));
  }
}

} // namespace mitcad
