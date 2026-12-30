// SPDX-License-Identifier: MIT
// Test steps for the orbit's center (mitcad#1791): the Orbit center
// preference in this test process (view-orbit-center), the fixed center
// and the last orbit's point (capture-view-orbit-center,
// expect-view-orbit-center), a model point's place in the view
// (capture-view-point, expect-view-point, capture-view-place) and input at
// it (click-view-point, click-view-point-offset, drag-view-point, drag-view-points
// between two model points (mitcad#3997), drag-view-points-then-click with a
// click right behind the drag (mitcad#6244), tooltip-view-point,
// drag-logged-to-view-point from a logged place, mitcad#2428), the model
// point at a place of the view (capture-view-place-point, mitcad#3487), the
// 3D mouse's Orbit center and the point its last turn turned about
// (space-mouse-orbit-center, expect-space-mouse-pivot,
// capture-space-mouse-pivot, mitcad#4007); see
// TestDriver.hpp.
#include "TestDriver.hpp"
#include "TestDriverSupport.hpp"

#include <cmath>
#include <functional>
#include <memory>
#include <optional>
#include <utility>

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEvent>
#include <QHelpEvent>
#include <QPoint>
#include <QPointF>
#include <QPointer>
#include <QRectF>
#include <QRegularExpression>
#include <QStringList>
#include <QtLogging>

#include <Graphic3d_Camera.hxx>
#include <gp_Pnt.hxx>

#include "../OcctViewer.hpp"
#include "../view/Navigation.hpp"

namespace mitcad {
namespace {

// "x,y,z" in millimetres.
std::optional<gp_Pnt> pointArg(const QString& text) {
  const QStringList parts = text.split(QLatin1Char(','));
  if (parts.size() != 3) {
    return std::nullopt;
  }
  double xyz[3] = {0.0, 0.0, 0.0};
  for (int i = 0; i < 3; ++i) {
    bool ok = false;
    xyz[i] = parts.at(i).trimmed().toDouble(&ok);
    if (!ok || !std::isfinite(xyz[i])) {
      return std::nullopt;
    }
  }
  return gp_Pnt(xyz[0], xyz[1], xyz[2]);
}

// "x,y" in the view's logical pixels.
std::optional<QPointF> placeArg(const QString& text) {
  const QStringList parts = text.split(QLatin1Char(','));
  if (parts.size() != 2) {
    return std::nullopt;
  }
  bool okX = false;
  bool okY = false;
  const QPointF place(parts.at(0).trimmed().toDouble(&okX), parts.at(1).trimmed().toDouble(&okY));
  if (!okX || !okY) {
    return std::nullopt;
  }
  return place;
}

QString pointText(const gp_Pnt& at) {
  return QStringLiteral("%1,%2,%3").arg(at.X(), 0, 'g', 17).arg(at.Y(), 0, 'g', 17).arg(at.Z(), 0, 'g', 17);
}

QString placeText(const QPointF& at) {
  return QStringLiteral("%1,%2").arg(at.x(), 0, 'f', 3).arg(at.y(), 0, 'f', 3);
}

// [button] [mods] after `from`: left, right or middle, and shift, ctrl,
// alt, meta joined by '+'.
bool mouseArgs(const QStringList& a, int from, Qt::MouseButton& button, Qt::KeyboardModifiers& modifiers) {
  button = Qt::LeftButton;
  modifiers = Qt::NoModifier;
  for (int i = from; i < a.size(); ++i) {
    const QString word = a.at(i).toLower();
    if (word == QLatin1String("left")) {
      button = Qt::LeftButton;
    } else if (word == QLatin1String("right")) {
      button = Qt::RightButton;
    } else if (word == QLatin1String("middle")) {
      button = Qt::MiddleButton;
    } else {
      for (const QString& key : word.split(QLatin1Char('+'))) {
        if (key == QLatin1String("shift")) {
          modifiers |= Qt::ShiftModifier;
        } else if (key == QLatin1String("ctrl")) {
          modifiers |= Qt::ControlModifier;
        } else if (key == QLatin1String("alt")) {
          modifiers |= Qt::AltModifier;
        } else if (key == QLatin1String("meta")) {
          modifiers |= Qt::MetaModifier;
        } else {
          return false;
        }
      }
    }
  }
  return true;
}

} // namespace

bool TestDriver::runOrbitCenterStep(const QString& name, const QStringList& a, int line) {
  const bool matches = name == QLatin1String("view-orbit-center") ||
                       name == QLatin1String("capture-view-orbit-center") ||
                       name == QLatin1String("expect-view-orbit-center") ||
                       name == QLatin1String("capture-view-point") || name == QLatin1String("expect-view-point") ||
                       name == QLatin1String("capture-view-place") || name == QLatin1String("click-view-point") ||
                       name == QLatin1String("click-view-point-now") ||
                       name == QLatin1String("drag-view-point") || name == QLatin1String("tooltip-view-point") ||
                       name == QLatin1String("drag-logged-to-view-point") ||
                       name == QLatin1String("drag-logged-to-view-point-now") ||
                       name == QLatin1String("wheel-view-point") ||
                       name == QLatin1String("capture-view-place-point") ||
                       name == QLatin1String("click-view-point-offset") ||
                       name == QLatin1String("move-view-point") || name == QLatin1String("hold-view-point") ||
                       name == QLatin1String("drag-view-points") ||
                       name == QLatin1String("drag-view-points-then-click") ||
                       name == QLatin1String("space-mouse-orbit-center") ||
                       name == QLatin1String("expect-space-mouse-pivot") ||
                       name == QLatin1String("capture-space-mouse-pivot");
  if (!matches) {
    return false;
  }
  auto* view = qobject_cast<OcctViewer*>(viewer());
  if (view == nullptr || !view->isValid()) {
    fail(line, QStringLiteral("%1 requires an initialized 3D view").arg(name));
    return true;
  }

  if (name == QLatin1String("view-orbit-center")) {
    // view-orbit-center model|cursor: Preferences › Navigation's Orbit
    // center in this test process only, not saved.
    if (a.at(0) != QLatin1String("model") && a.at(0) != QLatin1String("cursor")) {
      fail(line, QStringLiteral("view-orbit-center model|cursor"));
      return true;
    }
    NavigationSettings settings = view->navigation();
    settings.orbitCenter = orbitCenterFromId(a.at(0));
    view->setNavigation(settings);
    return true;
  }

  if (name == QLatin1String("space-mouse-orbit-center")) {
    // space-mouse-orbit-center model|selection [object|camera|fly]: the 3D
    // Mouse tab's Orbit center (mitcad#4007), and its Navigation mode when
    // given, in this test process only, not saved.
    const QString center = a.at(0);
    const QString mode = a.size() > 1 ? a.at(1) : QString();
    if ((center != QLatin1String("model") && center != QLatin1String("selection")) ||
        (!mode.isEmpty() && mode != QLatin1String("object") && mode != QLatin1String("camera") &&
         mode != QLatin1String("fly"))) {
      fail(line, QStringLiteral("space-mouse-orbit-center model|selection [object|camera|fly]"));
      return true;
    }
    NavigationSettings settings = view->navigation();
    settings.spaceMouse.orbitCenter = spaceMouseOrbitCenterFromId(center);
    if (!mode.isEmpty()) {
      settings.spaceMouse.mode = spaceMouseModeFromId(mode);
    }
    view->setNavigation(settings);
    qDebug().noquote() << QStringLiteral("TestDriver: 3D mouse orbit center %1, %2 mode")
                              .arg(QLatin1String(spaceMouseOrbitCenterId(view->navigation().spaceMouse.orbitCenter)),
                                   QLatin1String(spaceMouseModeId(view->navigation().spaceMouse.mode)));
    return true;
  }

  if (name == QLatin1String("expect-space-mouse-pivot")) {
    // expect-space-mouse-pivot <x,y,z> same|away [mm]: the last 3D mouse
    // turn turned about that point (within 0.01 mm or the given mm), or
    // about another point farther than that (mitcad#4007).
    const std::optional<gp_Pnt> wanted = pointArg(a.at(0));
    const bool same = a.at(1) == QLatin1String("same");
    bool ok = true;
    const double tolerance = a.size() > 2 ? a.at(2).toDouble(&ok) : 0.01;
    if (!wanted || (!same && a.at(1) != QLatin1String("away")) || !ok || !std::isfinite(tolerance) ||
        tolerance < 0.0) {
      fail(line, QStringLiteral("expect-space-mouse-pivot <x,y,z> same|away [mm]"));
      return true;
    }
    whenReady(
        [this, wanted, same, tolerance] {
          auto* shown = qobject_cast<OcctViewer*>(viewer());
          if (shown == nullptr) {
            return false;
          }
          const std::optional<gp_Pnt>& pivot = shown->lastSpaceMousePivot();
          m_waitDetail = pivot ? pointText(*pivot) : QStringLiteral("none");
          if (!pivot) {
            return false;
          }
          const double distance = pivot->Distance(*wanted);
          return same ? distance <= tolerance : distance > tolerance;
        },
        6, QStringLiteral("the last 3D mouse turn's center is not %1 %2").arg(a.at(1), a.at(0)));
    return true;
  }

  if (name == QLatin1String("capture-space-mouse-pivot")) {
    // capture-space-mouse-pivot <var>: the point the last 3D mouse turn
    // turned about, as x,y,z (mitcad#4007).
    const QString variable = a.at(0);
    const auto found = std::make_shared<QString>();
    whenReady(
        [this, found] {
          auto* shown = qobject_cast<OcctViewer*>(viewer());
          const std::optional<gp_Pnt> pivot = shown != nullptr ? shown->lastSpaceMousePivot() : std::nullopt;
          *found = pivot ? pointText(*pivot) : QString();
          m_waitDetail = pivot ? *found : QStringLiteral("none");
          return pivot.has_value();
        },
        6, QStringLiteral("no 3D mouse motion has turned"),
        [this, variable, found] {
          m_vars.insert(variable, *found);
          qDebug().noquote() << QStringLiteral("TestDriver: 3D mouse turned about %1").arg(*found);
        });
    return true;
  }

  if (name == QLatin1String("capture-view-orbit-center")) {
    // capture-view-orbit-center <var> fixed|last: the fixed center, or the
    // point the last orbit or turn turned about, as x,y,z.
    const bool fixed = a.at(1) == QLatin1String("fixed");
    if (!fixed && a.at(1) != QLatin1String("last")) {
      fail(line, QStringLiteral("capture-view-orbit-center <var> fixed|last"));
      return true;
    }
    const QString variable = a.at(0);
    const auto found = std::make_shared<QString>();
    whenReady(
        [this, fixed, found] {
          auto* shown = qobject_cast<OcctViewer*>(viewer());
          std::optional<gp_Pnt> center;
          if (shown != nullptr) {
            center = fixed ? shown->orbitCenter() : shown->lastOrbitPivot();
          }
          *found = center ? pointText(*center) : QString();
          m_waitDetail = center ? *found : QStringLiteral("none");
          return center.has_value();
        },
        6, fixed ? QStringLiteral("no orbit center is set") : QStringLiteral("no orbit has turned"),
        [this, variable, found] {
          m_vars.insert(variable, *found);
          qDebug().noquote() << QStringLiteral("TestDriver: orbit center %1").arg(*found);
        });
    return true;
  }

  if (name == QLatin1String("expect-view-orbit-center")) {
    // expect-view-orbit-center none|<x,y,z>: no fixed center, or one at
    // that point (within 1e-6 mm).
    const bool none = a.at(0) == QLatin1String("none");
    const std::optional<gp_Pnt> wanted = none ? std::nullopt : pointArg(a.at(0));
    if (!none && !wanted) {
      fail(line, QStringLiteral("expect-view-orbit-center none|<x,y,z>"));
      return true;
    }
    whenReady(
        [this, wanted] {
          auto* shown = qobject_cast<OcctViewer*>(viewer());
          if (shown == nullptr) {
            return false;
          }
          const std::optional<gp_Pnt>& center = shown->orbitCenter();
          m_waitDetail = center ? pointText(*center) : QStringLiteral("none");
          return wanted ? center && center->Distance(*wanted) <= 1e-6 : !center;
        },
        6, QStringLiteral("the orbit center is not %1").arg(a.at(0)));
    return true;
  }

  if (name == QLatin1String("capture-view-point")) {
    // capture-view-point <var> <x,y,z>: the model point's place in the
    // view (logical pixels), as x,y.
    const std::optional<gp_Pnt> point = pointArg(a.at(1));
    if (!point) {
      fail(line, QStringLiteral("capture-view-point <var> <x,y,z>"));
      return true;
    }
    view->settleCamera();
    m_vars.insert(a.at(0), placeText(view->toWidgetF(*point)));
    return true;
  }

  if (name == QLatin1String("capture-view-place")) {
    // capture-view-place <var> <x%> <y%>: that place of the view as x,y,
    // as click and drag take it.
    bool okX = false;
    bool okY = false;
    const double x = a.at(1).toDouble(&okX);
    const double y = a.at(2).toDouble(&okY);
    if (!okX || !okY) {
      fail(line, QStringLiteral("capture-view-place <var> <x%> <y%>"));
      return true;
    }
    m_vars.insert(a.at(0), placeText(QPointF(qRound(view->width() * x / 100.0), qRound(view->height() * y / 100.0))));
    return true;
  }

  if (name == QLatin1String("capture-view-place-point")) {
    // capture-view-place-point <var> <x%> <y%> (mitcad#3487): the model
    // point at that place of the view on the plane through the camera's
    // target square to the view (the depth whose points a zoom about the
    // cursor keeps in place), as x,y,z: a point under the cursor on a
    // design whose origin is not in the view.
    bool okX = false;
    bool okY = false;
    const double x = a.at(1).toDouble(&okX);
    const double y = a.at(2).toDouble(&okY);
    if (!okX || !okY || x < 0.0 || x > 100.0 || y < 0.0 || y > 100.0) {
      fail(line, QStringLiteral("capture-view-place-point <var> <x%> <y%>"));
      return true;
    }
    view->settleCamera();
    const occ::handle<Graphic3d_Camera>& camera = view->viewCamera();
    // Normalized device coordinates, -1 to 1 across the view (toWidgetF),
    // at the depth of the camera's target.
    const double depth = camera->Project(camera->Center()).Z();
    const gp_Pnt point = camera->UnProject(gp_Pnt(x / 50.0 - 1.0, 1.0 - y / 50.0, depth));
    m_vars.insert(a.at(0), pointText(point));
    qDebug().noquote() << QStringLiteral("TestDriver: %1 %2 at %3").arg(name, a.at(0), pointText(point));
    return true;
  }

  if (name == QLatin1String("expect-view-point")) {
    // expect-view-point <x,y,z> <x,y> same|moved <pixels>: the model
    // point's place in the view at most (same) or more than (moved) that
    // far from a place captured before.
    const std::optional<gp_Pnt> point = pointArg(a.at(0));
    const std::optional<QPointF> before = placeArg(a.at(1));
    const bool same = a.at(2) == QLatin1String("same");
    bool okTolerance = false;
    const double tolerance = a.at(3).toDouble(&okTolerance);
    if (!point || !before || (!same && a.at(2) != QLatin1String("moved")) || !okTolerance || tolerance < 0.0) {
      fail(line, QStringLiteral("expect-view-point <x,y,z> <x,y> same|moved <pixels>"));
      return true;
    }
    whenReady(
        [this, point, before, same, tolerance] {
          auto* shown = qobject_cast<OcctViewer*>(viewer());
          if (shown == nullptr) {
            return false;
          }
          shown->settleCamera();
          const QPointF now = shown->toWidgetF(*point);
          const double distance = std::hypot(now.x() - before->x(), now.y() - before->y());
          m_waitDetail = QStringLiteral("at %1, %2 px from %3").arg(placeText(now)).arg(distance, 0, 'f', 3)
                             .arg(placeText(*before));
          return std::isfinite(distance) && (same ? distance <= tolerance : distance > tolerance);
        },
        6,
        QStringLiteral("the place of %1 did not stay %2 within %3 px").arg(a.at(0), a.at(2), a.at(3)),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: view point %1").arg(m_waitDetail); });
    return true;
  }

  if (name == QLatin1String("tooltip-view-point")) {
    // tooltip-view-point <x,y,z>: the tooltip request a pointer resting at
    // the model point's place in the view brings (mitcad#2265: a Point
    // Cloud Deviation's point tells its distance), sent to the view as
    // Qt sends it after the hover delay.
    const std::optional<gp_Pnt> point = pointArg(a.at(0));
    if (!point) {
      fail(line, QStringLiteral("tooltip-view-point <x,y,z>"));
      return true;
    }
    view->settleCamera();
    const QPointF place = view->toWidgetF(*point);
    if (!QRectF(view->rect()).contains(place)) {
      fail(line, QStringLiteral("%1 is outside the view (at %2)").arg(a.at(0), placeText(place)));
      return true;
    }
    const QPoint at = place.toPoint();
    qDebug().noquote() << QStringLiteral("TestDriver: %1 at %2").arg(name, placeText(place));
    QHelpEvent help(QEvent::ToolTip, at, view->mapToGlobal(at));
    QCoreApplication::sendEvent(view, &help);
    return true;
  }

  if (name == QLatin1String("drag-logged-to-view-point") || name == QLatin1String("drag-logged-to-view-point-now")) {
    // drag-logged-to-view-point <regex> <x,y,z>: a drag from a logged place
    // (a Projects panel row) to the model point's place in the view, the
    // button held all the way, as the user drags a design onto the view
    // (mitcad#2428). The point's place is taken once the logged one is
    // there.
    const QRegularExpression first(a.at(0));
    const std::optional<gp_Pnt> point = pointArg(a.at(1));
    if (!first.isValid() || !point) {
      fail(line, QStringLiteral("drag-logged-to-view-point <regex> <x,y,z>"));
      return true;
    }
    const auto from = std::make_shared<QPoint>();
    const QPointer<OcctViewer> target(view);
    whenReady([this, first, from] { return loggedPoint(first, 0, *from); }, 6,
              QStringLiteral("no place logged for '%1'").arg(a.at(0)),
              [this, target, from, at = *point, text = a.at(1), line] {
                if (!target) {
                  fail(line, QStringLiteral("the 3D view is gone"));
                  return;
                }
                target->settleCamera();
                const QPointF place = target->toWidgetF(at);
                if (!QRectF(target->rect()).contains(place)) {
                  fail(line, QStringLiteral("%1 is outside the view (at %2)").arg(text, placeText(place)));
                  return;
                }
                qDebug().noquote() << QStringLiteral("TestDriver: drag-logged-to-view-point to %1").arg(placeText(place));
                queueDrag(*from, target->mapTo(topWindow(), place.toPoint()), Qt::LeftButton, Qt::NoModifier);
              },
              topWindow());
    return true;
  }

  if (name == QLatin1String("move-view-point")) {
    // move-view-point <x,y,z> [mods] (mitcad#3467): the pointer moved, no
    // button held, to the model point's place in the view, so that the
    // view's hover takes what is there (Blend Curve's provisional end
    // marker); with the keys held (mitcad#4873: Hole's marker while Ctrl
    // is down). The view has to rest first: while it navigates, and for its
    // quiet time after a camera change, it holds the hover's pick back, and
    // takes it at the end only where the system's own pointer is over the
    // view (OcctViewer::resumeHover), which the driver's is not: the hover
    // was lost where no real pointer was over the window (Windows).
    const std::optional<gp_Pnt> point = pointArg(a.at(0));
    Qt::MouseButton unused = Qt::NoButton;
    Qt::KeyboardModifiers modifiers;
    if (!point || !mouseArgs(a, 1, unused, modifiers)) {
      fail(line, QStringLiteral("move-view-point <x,y,z> [mods]"));
      return true;
    }
    view->settleCamera();
    const QPointer<OcctViewer> target(view);
    const auto since = std::make_shared<QElapsedTimer>();
    since->start();
    whenReady(
        [target, since] {
          // A view that goes on turning (Turntable) is not waited for.
          return !target || !target->isNavigating() || since->elapsed() >= testdriver::kSettleLimitMs;
        },
        6, QStringLiteral("the view did not come to rest"),
        [this, target, name, at = *point, text = a.at(0), modifiers, line] {
          if (!target) {
            fail(line, QStringLiteral("the 3D view is gone"));
            return;
          }
          const QPointF place = target->toWidgetF(at);
          if (!QRectF(target->rect()).contains(place)) {
            fail(line, QStringLiteral("%1 is outside the view (at %2)").arg(text, placeText(place)));
            return;
          }
          qDebug().noquote() << QStringLiteral("TestDriver: %1 at %2%3%4")
                                    .arg(name, placeText(place),
                                         target->isCovered(place) ? QStringLiteral(", covered by a card or a control")
                                                                  : QString(),
                                         target->isNavigating() ? QStringLiteral(", the view still moving") : QString());
          const QPoint inWindow = target->mapTo(topWindow(), place.toPoint());
          queue([this, inWindow, modifiers] {
            sendMouse(QEvent::MouseMove, inWindow, Qt::NoButton, Qt::NoButton, modifiers);
          });
        },
        topWindow());
    return true;
  }

  if (name == QLatin1String("hold-view-point")) {
    // hold-view-point <x,y,z> (mitcad#3544): a left press held still at
    // the model point's place in the view until the pick list opens, then
    // let go, as hold-pick at an item's place (Move/Copy's close-up of the
    // points beside the list).
    const std::optional<gp_Pnt> point = pointArg(a.at(0));
    if (!point) {
      fail(line, QStringLiteral("hold-view-point <x,y,z>"));
      return true;
    }
    view->settleCamera();
    const QPointF place = view->toWidgetF(*point);
    if (!QRectF(view->rect()).contains(place)) {
      fail(line, QStringLiteral("%1 is outside the view (at %2)").arg(a.at(0), placeText(place)));
      return true;
    }
    const QPoint at = view->mapTo(topWindow(), place.toPoint());
    qDebug().noquote() << QStringLiteral("TestDriver: %1 at %2").arg(name, placeText(place));
    queue([this, at] { sendMouse(QEvent::MouseMove, at, Qt::NoButton, Qt::NoButton, Qt::NoModifier); });
    const int since = lineCount();
    const auto held = std::make_shared<QElapsedTimer>();
    queue([this, at, held] {
      held->start();
      sendMouse(QEvent::MouseButtonPress, at, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
    });
    queueHoldRelease(at, since, 3000, held);
    return true;
  }

  if (name == QLatin1String("wheel-view-point")) {
    // wheel-view-point <x,y,z> <notches> (mitcad#2684): the wheel turned
    // at the model point's place in the view (positive: zoom in), so that
    // a zoom about the cursor keeps the point where it is.
    const std::optional<gp_Pnt> point = pointArg(a.at(0));
    bool okNotches = false;
    const int notches = a.at(1).toInt(&okNotches);
    if (!point || !okNotches || notches == 0) {
      fail(line, QStringLiteral("wheel-view-point <x,y,z> <notches>"));
      return true;
    }
    view->settleCamera();
    const QPointF place = view->toWidgetF(*point);
    if (!QRectF(view->rect()).contains(place)) {
      fail(line, QStringLiteral("%1 is outside the view (at %2)").arg(a.at(0), placeText(place)));
      return true;
    }
    const QPoint at = view->mapTo(topWindow(), place.toPoint());
    qDebug().noquote() << QStringLiteral("TestDriver: %1 at %2").arg(name, placeText(place));
    queue([this, at] { sendMouse(QEvent::MouseMove, at, Qt::NoButton, Qt::NoButton, Qt::NoModifier); });
    queue([this, at, notches] { sendWheel(at, notches, Qt::NoModifier); });
    return true;
  }

  if (name == QLatin1String("drag-view-points")) {
    // drag-view-points <x,y,z> <x,y,z> [button] [mods] (mitcad#3997): a
    // drag from the first model point's place in the view to the second's,
    // the button held all the way (a left one a window selection, or a
    // command's drag on its plane: Place Component's block of grid cells).
    const std::optional<gp_Pnt> from = pointArg(a.at(0));
    const std::optional<gp_Pnt> to = pointArg(a.at(1));
    Qt::MouseButton button = Qt::LeftButton;
    Qt::KeyboardModifiers modifiers;
    if (!from || !to || !mouseArgs(a, 2, button, modifiers)) {
      fail(line, QStringLiteral("drag-view-points <x,y,z> <x,y,z> [button] [mods]"));
      return true;
    }
    view->settleCamera();
    const QPointF start = view->toWidgetF(*from);
    const QPointF end = view->toWidgetF(*to);
    for (const auto& [text, place] : {std::make_pair(a.at(0), start), std::make_pair(a.at(1), end)}) {
      if (!QRectF(view->rect()).contains(place)) {
        fail(line, QStringLiteral("%1 is outside the view (at %2)").arg(text, placeText(place)));
        return true;
      }
    }
    qDebug().noquote() << QStringLiteral("TestDriver: %1 from %2 to %3").arg(name, placeText(start), placeText(end));
    queueDrag(view->mapTo(topWindow(), start.toPoint()), view->mapTo(topWindow(), end.toPoint()), button, modifiers);
    return true;
  }

  if (name == QLatin1String("drag-view-points-then-click")) {
    // drag-view-points-then-click <x,y,z> <x,y,z> <x,y,z> (mitcad#6244): a
    // left drag from the first model point's place to the second's, then a
    // click at the third's. The drag's release, the move to the click and
    // its press are sent in one turn of the event loop, so no frame is drawn
    // between them, as when a quick click overtakes a large design's frame.
    QPoint places[3];
    QStringList texts;
    view->settleCamera();
    for (int i = 0; i < 3; ++i) {
      const std::optional<gp_Pnt> model = pointArg(a.at(i));
      if (!model) {
        fail(line, QStringLiteral("drag-view-points-then-click <x,y,z> <x,y,z> <x,y,z>"));
        return true;
      }
      const QPointF at = view->toWidgetF(*model);
      if (!QRectF(view->rect()).contains(at)) {
        fail(line, QStringLiteral("%1 is outside the view (at %2)").arg(a.at(i), placeText(at)));
        return true;
      }
      places[i] = view->mapTo(topWindow(), at.toPoint());
      texts.append(placeText(at));
    }
    qDebug().noquote() << QStringLiteral("TestDriver: %1 from %2 to %3, click at %4")
                              .arg(name, texts.at(0), texts.at(1), texts.at(2));
    queueDrag(places[0], places[1], Qt::LeftButton, Qt::NoModifier);
    // The drag's last action is its release.
    const std::function<void()> release = m_micro.back();
    m_micro.pop_back();
    const QPoint click = places[2];
    queue([this, release, click] {
      release();
      sendMouse(QEvent::MouseMove, click, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
      sendMouse(QEvent::MouseButtonPress, click, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
    });
    queue([this, click] {
      sendMouse(QEvent::MouseButtonRelease, click, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
    });
    return true;
  }

  // click-view-point <x,y,z> [button] [mods], drag-view-point <x,y,z> <dx>
  // <dy> [button] [mods]: at the model point's place in the view;
  // click-view-point-offset <x,y,z> <dx> <dy> [button] [mods]: dx, dy
  // logical pixels from it (beside an outline, mitcad#3583).
  // click-view-point-now: click-view-point while a job computes the model
  // (mitcad#7526).
  const bool drag = name == QLatin1String("drag-view-point");
  const bool offset = name == QLatin1String("click-view-point-offset");
  const std::optional<gp_Pnt> point = pointArg(a.at(0));
  double dx = 0.0;
  double dy = 0.0;
  bool okDx = true;
  bool okDy = true;
  if ((drag || offset) && a.size() >= 3) {
    dx = a.at(1).toDouble(&okDx);
    dy = a.at(2).toDouble(&okDy);
  }
  Qt::MouseButton button = Qt::LeftButton;
  Qt::KeyboardModifiers modifiers;
  if (!point || ((drag || offset) && (a.size() < 3 || !okDx || !okDy)) ||
      !mouseArgs(a, (drag || offset) ? 3 : 1, button, modifiers)) {
    fail(line, drag     ? QStringLiteral("drag-view-point <x,y,z> <dx> <dy> [button] [mods]")
               : offset ? QStringLiteral("click-view-point-offset <x,y,z> <dx> <dy> [button] [mods]")
                        : QStringLiteral("click-view-point <x,y,z> [button] [mods]"));
    return true;
  }
  view->settleCamera();
  QPointF place = view->toWidgetF(*point) + (offset ? QPointF(dx, dy) : QPointF());
  // Under a command's card that came after the fit, the press reached the
  // card (the Floating layout, mitcad#7356).
  if (view->isUnderCard(place) && fitBesideCards(QStringLiteral("the point lies under a card"))) {
    view->settleCamera();
    place = view->toWidgetF(*point) + (offset ? QPointF(dx, dy) : QPointF());
  }
  if (!QRectF(view->rect()).contains(place)) {
    fail(line, QStringLiteral("%1 is outside the view (at %2)").arg(a.at(0), placeText(place)));
    return true;
  }
  const QPoint at = view->mapTo(topWindow(), place.toPoint());
  qDebug().noquote() << QStringLiteral("TestDriver: %1 at %2").arg(name, placeText(place));
  if (drag) {
    queueDrag(at, at + QPoint(qRound(dx), qRound(dy)), button, modifiers);
  } else {
    queueClick(at, button, modifiers, 1);
  }
  return true;
}

// This file's steps (mitcad#2173): their specs, run by its run function before the others.
namespace {

const TestDriver::StepSpec kStepSpecs[] = {
    // The orbit's center (mitcad#1791, TestDriverOrbitCenter.cpp).
    {"view-orbit-center", 1, 1, TestDriver::kIdle},
    {"capture-view-orbit-center", 2, 2, TestDriver::kIdle},
    {"expect-view-orbit-center", 1, 1, TestDriver::kIdle},
    {"capture-view-point", 2, 2, TestDriver::kIdle},
    {"capture-view-place", 3, 3, TestDriver::kIdle},
    {"expect-view-point", 4, 4, TestDriver::kIdle},
    {"click-view-point", 1, 3, TestDriver::kInputOfMain},
    // The same while a job computes the model (mitcad#7526).
    {"click-view-point-now", 1, 3, TestDriver::kPlain},
    {"drag-view-point", 3, 5, TestDriver::kInputOfMain},
    // A tooltip at a model point (mitcad#2265).
    {"tooltip-view-point", 1, 1, TestDriver::kInputOfMain},
    // A design dragged from the Projects panel onto the view (mitcad#2428).
    {"drag-logged-to-view-point", 2, 2, TestDriver::kInputOfMain},
    // The same while a job computes the model (mitcad#6373).
    {"drag-logged-to-view-point-now", 2, 2, TestDriver::kPlain},
    // The wheel at a model point (mitcad#2684).
    {"wheel-view-point", 2, 2, TestDriver::kInputOfMain},
    // The model point at a place of the view (mitcad#3487).
    {"capture-view-place-point", 3, 3, TestDriver::kIdle},
    // A click beside a model point's place (mitcad#3583).
    {"click-view-point-offset", 3, 5, TestDriver::kInputOfMain},
    // The pointer moved to a model point's place (mitcad#3467).
    {"move-view-point", 1, 2, TestDriver::kInputOfMain},
    // A press held still at a model point's place (mitcad#3544).
    {"hold-view-point", 1, 1, TestDriver::kInputOfMain},
    // A drag from one model point's place to another's (mitcad#3997).
    {"drag-view-points", 2, 4, TestDriver::kInputOfMain},
    // The same with a click before the next frame (mitcad#6244).
    {"drag-view-points-then-click", 3, 3, TestDriver::kInputOfMain},
    // The 3D mouse's Orbit center Selection (mitcad#4007).
    {"space-mouse-orbit-center", 1, 2, TestDriver::kIdle},
    {"expect-space-mouse-pivot", 2, 3, TestDriver::kIdle},
    {"capture-space-mouse-pivot", 1, 1, TestDriver::kIdle},
};

} // namespace

const TestDriver::StepArea TestDriver::kOrbitCenterSteps{
    kStepSpecs, std::size(kStepSpecs), nullptr};

} // namespace mitcad
