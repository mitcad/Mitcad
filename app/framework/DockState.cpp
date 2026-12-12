// SPDX-License-Identifier: MIT
#include "framework/DockState.hpp"

#include "framework/FloatingPanelWindow.hpp"
#include "framework/WindowPlace.hpp"

#include <QDockWidget>
#include <QList>
#include <QPair>
#include <QMainWindow>
#include <QScreen>
#include <QSettings>
#include <QVariant>

#include <algorithm>
#include <utility>

namespace mitcad {
namespace {

constexpr const char* kGroup = "dockState";

QString key(const QString& group, const char* name) { return QStringLiteral("%1/%2").arg(group, QLatin1String(name)); }

QString floatingPrefix(const QString& group) { return group + QStringLiteral("/floating/"); }

QString floatingKey(const QString& group, const QString& dock, const char* name) {
  return QStringLiteral("%1%2/%3").arg(floatingPrefix(group), dock, QLatin1String(name));
}

QList<QDockWidget*> docksOf(const QMainWindow& window) {
  return window.findChildren<QDockWidget*>(QString(), Qt::FindDirectChildrenOnly);
}

QString rectText(const QRect& rect) {
  return QStringLiteral("%1,%2 %3x%4").arg(rect.x()).arg(rect.y()).arg(rect.width()).arg(rect.height());
}

} // namespace

KeptDockState savedDockState(const QSettings& settings) {
  return savedDockStateIn(settings, QLatin1String(kGroup));
}

void saveDockState(QSettings& settings, const KeptDockState& kept) {
  forgetDockState(settings);
  saveDockStateIn(settings, QLatin1String(kGroup), kept);
}

void forgetDockState(QSettings& settings) { settings.remove(QLatin1String(kGroup)); }

KeptDockState savedDockStateIn(const QSettings& settings, const QString& group) {
  KeptDockState kept;
  kept.version = settings.value(key(group, "version"), 0).toInt();
  kept.state = settings.value(key(group, "state")).toByteArray();
  kept.docks = settings.value(key(group, "docks")).toStringList();
  kept.shown = settings.value(key(group, "shown")).toStringList();
  const QString prefix = floatingPrefix(group);
  for (const QString& entry : settings.allKeys()) {
    if (!entry.startsWith(prefix)) {
      continue;
    }
    const QString dock = entry.mid(prefix.size()).section(QLatin1Char('/'), 0, 0);
    if (dock.isEmpty() || kept.floating.contains(dock)) {
      continue;
    }
    KeptDockState::Floating floating;
    floating.frame = settings.value(floatingKey(group, dock, "frame")).toRect();
    floating.geometry = settings.value(floatingKey(group, dock, "geometry")).toRect();
    floating.screen = settings.value(floatingKey(group, dock, "screen")).toString();
    kept.floating.insert(dock, floating);
  }
  return kept;
}

void saveDockStateIn(QSettings& settings, const QString& group, const KeptDockState& kept) {
  // The group's whole state goes (its floating docks too), not the other
  // keys a caller keeps beside it (a captured layout's name).
  for (const char* name : {"version", "state", "docks", "shown"}) {
    settings.remove(key(group, name));
  }
  settings.remove(group + QStringLiteral("/floating"));
  if (!kept.valid()) {
    return;
  }
  settings.setValue(key(group, "version"), kept.version);
  settings.setValue(key(group, "state"), kept.state);
  settings.setValue(key(group, "docks"), kept.docks);
  settings.setValue(key(group, "shown"), kept.shown);
  for (auto it = kept.floating.cbegin(); it != kept.floating.cend(); ++it) {
    settings.setValue(floatingKey(group, it.key(), "frame"), it->frame);
    settings.setValue(floatingKey(group, it.key(), "geometry"), it->geometry);
    settings.setValue(floatingKey(group, it.key(), "screen"), it->screen);
  }
}

KeptDockState dockStateOf(QMainWindow& window, const QStringList& leftOut, const QStringList& shownOutside) {
  KeptDockState kept;
  kept.version = kDockStateVersion;
  kept.state = window.saveState(kDockStateVersion);
  for (QDockWidget* dock : docksOf(window)) {
    const QString name = dock->objectName();
    if (name.isEmpty() || leftOut.contains(name)) {
      continue;
    }
    kept.docks << name;
    if (dock->isHidden() && shownOutside.contains(name)) {
      kept.shown << name;
    }
    if (dock->isFloating()) {
      KeptDockState::Floating floating;
      floating.frame = dock->frameGeometry();
      floating.geometry = dock->geometry();
      if (const QScreen* screen = dock->screen()) {
        floating.screen = screen->name();
      }
      kept.floating.insert(name, floating);
    }
  }
  return kept;
}

DockRestore restoreDockState(QMainWindow& window, const KeptDockState& kept,
                             const QHash<QString, Qt::DockWidgetArea>& defaultAreas, const QStringList& leftOut,
                             bool keepFloating) {
  DockRestore result;
  if (!kept.valid()) {
    return result;
  }
  if (kept.version != kDockStateVersion) {
    result.ignored = QStringLiteral("kept by version %1 of the docks, this is %2").arg(kept.version).arg(kDockStateVersion);
    return result;
  }
  const QList<QDockWidget*> docks = docksOf(window);
  for (const QString& name : kept.docks) {
    if (window.findChild<QDockWidget*>(name, Qt::FindDirectChildrenOnly) == nullptr) {
      result.ignored = QStringLiteral("it names a dock %1 this window has not").arg(name);
      return result;
    }
  }
  // Docks the state does not stand for keep the visibility they have.
  QHash<QDockWidget*, bool> hiddenBefore;
  for (QDockWidget* dock : docks) {
    hiddenBefore.insert(dock, dock->isHidden());
  }
  // The docks left out are nameless while the state is applied, so that it
  // does not place them where it has them (a Render workspace dock moved in
  // that workspace): Qt keeps a dock its state does not name in the area it
  // was in. Moving a dock after restoreState is no way: on a window not yet
  // shown, Qt applies the restored layout again when it first lays the
  // window out, and a dock taken out of the layout meanwhile is gone from it.
  QList<QPair<QDockWidget*, QString>> renamed;
  for (QDockWidget* dock : docks) {
    if (leftOut.contains(dock->objectName())) {
      renamed.append({dock, dock->objectName()});
      dock->setObjectName(QString());
    }
  }
  // The floating panels that are windows of the system's own
  // (FloatingPanelWindow, mitcad#3259) are shown once, as such, at their
  // places (mitcad#4334, GitHub mitcad/Mitcad#1495). restoreState shows each
  // floating dock as Qt's frameless tool window, and FloatingPanelWindow
  // then hid it, made it the system's window and showed it again a moment
  // later: the window manager got the same window to manage twice within a
  // few milliseconds, as two kinds of window, and under GNOME on XWayland
  // it went on hiding, framing and placing the Browser again and again.
  // restoreState floats them out of sight (no native window is shown while
  // WA_DontShowOnScreen is on); each is made the system's window and shown
  // below, once.
  QList<QPair<QDockWidget*, bool>> unshown;
  for (auto it = kept.floating.cbegin(); it != kept.floating.cend(); ++it) {
    auto* dock = window.findChild<QDockWidget*>(it.key(), Qt::FindDirectChildrenOnly);
    if (dock == nullptr || leftOut.contains(it.key()) || !kept.docks.contains(it.key()) ||
        !FloatingPanelWindow::installedOn(dock)) {
      continue;
    }
    unshown.append({dock, !dock->isHidden()});
    // Hidden first: the attribute on a shown window would hide its native
    // window behind Qt's back.
    dock->hide();
    dock->setAttribute(Qt::WA_DontShowOnScreen, true);
  }
  const bool restored = window.restoreState(kept.state, kDockStateVersion);
  for (const auto& [dock, name] : std::as_const(renamed)) {
    dock->setObjectName(name);
  }
  // Shown by the arrangement: shown below, the native window then.
  QList<QDockWidget*> toShow;
  for (const auto& [dock, shownBefore] : std::as_const(unshown)) {
    const bool shown = restored ? !dock->isHidden() : shownBefore;
    dock->hide();
    dock->setAttribute(Qt::WA_DontShowOnScreen, false);
    if (shown) {
      toShow << dock;
    }
  }
  if (!restored) {
    for (QDockWidget* dock : std::as_const(toShow)) {
      dock->show();
    }
    result.ignored = QStringLiteral("it did not restore");
    return result;
  }
  result.restored = true;
  for (QDockWidget* dock : docks) {
    const QString name = dock->objectName();
    if (kept.docks.contains(name) && !leftOut.contains(name)) {
      continue;
    }
    dock->setVisible(!hiddenBefore.value(dock, true));
    // Qt does not say where restoreState leaves a dock its state does not
    // name: one that is not at its own area is moved there by the caller
    // once the window has shown.
    const Qt::DockWidgetArea area = defaultAreas.value(name, Qt::NoDockWidgetArea);
    if (dock->isFloating() || (area != Qt::NoDockWidgetArea && window.dockWidgetArea(dock) != area)) {
      result.misplaced << name;
    }
  }
  // Floating docks: at their kept frames only where that frame is wholly on
  // its connected screen, read from the kept frame (not from where
  // restoreState put the dock, which Qt may have moved onto a screen);
  // otherwise back into their docks. Docks on the screens still connected
  // are not touched.
  const QList<ScreenArea> screens = connectedScreenAreas();
  for (const QString& name : kept.docks) {
    auto* dock = window.findChild<QDockWidget*>(name, Qt::FindDirectChildrenOnly);
    if (dock == nullptr || leftOut.contains(name) || !dock->isFloating()) {
      continue;
    }
    if (!keepFloating) {
      dock->setFloating(false);
      result.docked << QStringLiteral("%1 docked: new window").arg(name);
      continue;
    }
    const auto floating = kept.floating.constFind(name);
    if (floating == kept.floating.cend()) {
      continue;
    }
    // A panel with the system's title bar (mitcad#3259) also where the
    // system tiled or maximized it and counts its borders past the screen.
    if (!floatingPlaceStays(floating->frame, floating->geometry, floating->screen, screens)) {
      dock->setFloating(false);
      // Its screen not connected, or connected and the kept frame not within
      // its available area (half off it, its title bar above its top).
      const bool connected =
          floating->screen.isEmpty() || std::any_of(screens.cbegin(), screens.cend(), [&floating](const ScreenArea& area) {
            return area.name == floating->screen;
          });
      result.docked << (connected ? QStringLiteral("%1 docked: off its screen at %2").arg(name, rectText(floating->frame))
                                  : QStringLiteral("%1 docked: screen gone").arg(name));
      continue;
    }
    if (floating->geometry.isValid()) {
      dock->setGeometry(floating->geometry);
    }
  }
  // The floating panels kept out of sight: the system's windows at their
  // places, then shown, each once; those docked above shown in their docks.
  for (const auto& entry : std::as_const(unshown)) {
    QDockWidget* dock = entry.first;
    if (dock->isFloating()) {
      FloatingPanelWindow::prepare(dock);
    }
    if (toShow.contains(dock)) {
      dock->show();
    }
  }
  // Hidden only by the Start page or the Render workspace when it was kept.
  for (const QString& name : kept.shown) {
    auto* dock = window.findChild<QDockWidget*>(name, Qt::FindDirectChildrenOnly);
    if (dock != nullptr && !leftOut.contains(name)) {
      dock->show();
    }
  }
  return result;
}

void placeDocksAtTheirAreas(QMainWindow& window, const QStringList& names,
                            const QHash<QString, Qt::DockWidgetArea>& defaultAreas) {
  for (const QString& name : names) {
    auto* dock = window.findChild<QDockWidget*>(name, Qt::FindDirectChildrenOnly);
    const Qt::DockWidgetArea area = defaultAreas.value(name, Qt::NoDockWidgetArea);
    if (dock == nullptr || area == Qt::NoDockWidgetArea) {
      continue;
    }
    const bool hidden = dock->isHidden();
    if (dock->isFloating()) {
      dock->setFloating(false);
    }
    if (window.dockWidgetArea(dock) != area) {
      window.removeDockWidget(dock);
      window.addDockWidget(area, dock);
    }
    dock->setVisible(!hidden);
  }
}

QString dockAreaName(const QMainWindow& window, const QDockWidget& dock) {
  if (dock.isFloating()) {
    return QStringLiteral("floating");
  }
  switch (window.dockWidgetArea(const_cast<QDockWidget*>(&dock))) {
  case Qt::LeftDockWidgetArea:
    return QStringLiteral("left");
  case Qt::RightDockWidgetArea:
    return QStringLiteral("right");
  case Qt::TopDockWidgetArea:
    return QStringLiteral("top");
  case Qt::BottomDockWidgetArea:
    return QStringLiteral("bottom");
  default:
    return QStringLiteral("none");
  }
}

QString dockArrangementDescription(const QMainWindow& window, const QStringList& names) {
  QStringList parts;
  for (const QString& name : names) {
    const auto* dock = window.findChild<QDockWidget*>(name, Qt::FindDirectChildrenOnly);
    if (dock == nullptr) {
      continue;
    }
    QString part = QStringLiteral("%1 %2").arg(name, dockAreaName(window, *dock));
    if (dock->isFloating()) {
      part += QStringLiteral(" ") + rectText(dock->frameGeometry());
      if (const QScreen* screen = dock->screen()) {
        part += QStringLiteral(" on %1").arg(screen->name());
      }
    }
    if (dock->isHidden()) {
      part += QStringLiteral(" hidden");
    }
    parts << part;
  }
  return parts.join(QStringLiteral(", "));
}

} // namespace mitcad
