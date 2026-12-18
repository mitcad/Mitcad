// SPDX-License-Identifier: MIT
#include "framework/WindowPlace.hpp"

#include "framework/InterfaceSize.hpp"
#include "platform/PresentDiagnostics.hpp"
#include "platform/WindowsFrame.hpp"

#include <algorithm>
#include <cstdlib>

#include <QDebug>
#include <QEvent>
#include <QGuiApplication>
#include <QMargins>
#include <QObject>
#include <QPointer>
#include <QScreen>
#include <QSettings>
#include <QStringList>
#include <QTimer>
#include <QVariant>
#include <QWidget>
#include <QtLogging>

namespace mitcad {
namespace {

constexpr const char* kGeometryKey = "mainWindow/geometry";
constexpr const char* kFrameKey = "mainWindow/frame";
constexpr const char* kScreenKey = "mainWindow/screen";
constexpr const char* kMaximizedKey = "mainWindow/maximized";
constexpr const char* kFullScreenKey = "mainWindow/fullScreen";

// A kept size beyond any screen is not a window's.
constexpr int kLargest = 100000;
// The title bar and borders of a window whose own were never measured: a
// typical size, in logical pixels (as FitToScreen's).
constexpr QMargins kTypicalFrame(8, 40, 8, 8);
// How far a new window is cascaded where the title bar's height is not
// known (no window manager draws one).
constexpr int kCascadeStep = 28;

// The connected screens' available areas, the index of the screen named
// `name` (else the primary's) and of `screen` (else -1).
struct Screens {
  QList<QRect> available;
  int named = -1;
  int primary = 0;
  int of = -1;
};

Screens connectedScreens(const QString& name, const QScreen* screen = nullptr) {
  Screens result;
  const QList<QScreen*> screens = QGuiApplication::screens();
  const QScreen* primary = QGuiApplication::primaryScreen();
  for (int i = 0; i < screens.size(); ++i) {
    result.available.append(screens.at(i)->availableGeometry());
    if (screens.at(i) == primary) {
      result.primary = i;
    }
    if (result.named < 0 && !name.isEmpty() && screens.at(i)->name() == name) {
      result.named = i;
    }
    if (screens.at(i) == screen) {
      result.of = i;
    }
  }
  return result;
}

// The window's own area inside `frame`, at least one pixel.
QRect innerOf(const QRect& frame, const QMargins& margins) {
  const QRect inner = frame.marginsRemoved(margins);
  return QRect(inner.topLeft(), inner.size().expandedTo(QSize(1, 1)));
}

// Gives a top-level window a state (maximized, full screen) once it has
// shown in its normal state at its place, in the event loop after its
// first show; then ends. The platform takes that place as the window's
// normal one, where leaving the state brings it back.
class StateAfterShow final : public QObject {
public:
  StateAfterShow(QWidget* window, Qt::WindowStates state) : QObject(window), m_state(state) {
    window->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::Show && watched == parent()) {
      watched->removeEventFilter(this);
      const QPointer<QWidget> window(static_cast<QWidget*>(watched));
      const Qt::WindowStates state = m_state;
      QTimer::singleShot(0, window.data(), [window, state] {
        if (window != nullptr && window->isVisible()) {
          window->setWindowState(
              (window->windowState() & ~(Qt::WindowMaximized | Qt::WindowFullScreen | Qt::WindowMinimized)) | state);
        }
      });
      deleteLater();
    }
    return QObject::eventFilter(watched, event);
  }

private:
  Qt::WindowStates m_state;
};

QString rectText(const QRect& rect) {
  return QStringLiteral("%1,%2 %3x%4").arg(rect.x()).arg(rect.y()).arg(rect.width()).arg(rect.height());
}

// Windows (mitcad#3503): keeps the normal place a restored window was made
// at under the maximized state it is first shown in. The system takes the
// window's frame before the show as its normal place (rcNormalPosition);
// should that place change while the window is zoomed (a frame set on a
// maximized window may become its normal place), the place read at the
// show is given back, so that leaving maximized brings back the kept place
// (mitcad#1710). When Qt makes the window normal and the system leaves it
// at its maximized frame (Windows' session 0 restores a window first shown
// maximized so; Qt then took that frame as the normal place), the window is
// brought to the kept normal place. Ends when the window has left
// maximized or moves to another screen (the system moves the normal place
// with it there), and at once where the system's placement is not known
// (other platforms: the win:: stubs).
class NormalPlaceUnderMaximized final : public QObject {
public:
  explicit NormalPlaceUnderMaximized(QWidget* window) : QObject(window) { window->installEventFilter(this); }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched != parent()) {
      return QObject::eventFilter(watched, event);
    }
    auto* window = static_cast<QWidget*>(watched);
    switch (event->type()) {
    case QEvent::Show:
      // Sent before the native window is shown: its frame is still the
      // normal one.
      if (!m_known) {
        m_known = win::normalPlacement(window, m_normal);
        m_screen = window->screen();
        if (!m_known) {
          end(window);
          break;
        }
        const QPointer<QWidget> guard(window);
        QTimer::singleShot(0, this, [this, guard] {
          if (guard != nullptr) {
            keep(guard);
          }
        });
      }
      break;
    case QEvent::Move:
    case QEvent::Resize:
      if (m_known) {
        keep(window);
      }
      break;
    case QEvent::WindowStateChange:
      if (m_known && !m_leaving && !window->isMaximized()) {
        // After the system's own restore has run.
        m_leaving = true;
        const QPointer<QWidget> guard(window);
        QTimer::singleShot(0, this, [this, guard] {
          if (guard != nullptr) {
            leave(guard);
          }
        });
      }
      break;
    default:
      break;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  void keep(QWidget* window) {
    if (m_ended || !window->isVisible() || !window->isMaximized() || window->isFullScreen() ||
        !win::windowZoomed(window)) {
      return;
    }
    if (window->screen() != m_screen) {
      end(window);
      return;
    }
    QRect client;
    QRect monitor;
    QRect work;
    win::nativeWindowRects(window, m_zoomedFrame, client, monitor, work);
    QRect now;
    if (!win::normalPlacement(window, now) || now == m_normal) {
      return;
    }
    if (win::setNormalPlacement(window, m_normal)) {
      qInfo().noquote() << QStringLiteral("Window place: the kept normal place given back under the maximized state "
                                          "(the system had %1,%2 %3x%4)")
                               .arg(now.x()).arg(now.y()).arg(now.width()).arg(now.height());
    }
  }

  // The window left maximized: where the system left it at its maximized
  // frame, the kept normal place.
  void leave(QWidget* window) {
    QRect frame;
    QRect client;
    QRect monitor;
    QRect work;
    if (!m_ended && m_zoomedFrame.isValid() && !window->isMinimized() && !window->isFullScreen() &&
        win::nativeWindowRects(window, frame, client, monitor, work)) {
      if (frame == m_zoomedFrame && win::restoreNormalPlacement(window, m_normal)) {
        qInfo().noquote() << QStringLiteral("Window place: made normal at the kept normal place %1 (the system had "
                                            "left it at its maximized frame %2)")
                                 .arg(rectText(m_normal), rectText(frame));
      } else {
        qDebug().noquote() << QStringLiteral("Window place: made normal, the system's window %1 (maximized %2)")
                                  .arg(rectText(frame), rectText(m_zoomedFrame));
      }
    }
    end(window);
  }

  void end(QWidget* window) {
    if (m_ended) {
      return;
    }
    m_ended = true;
    window->removeEventFilter(this);
    deleteLater();
  }

  QRect m_normal;
  // The system's frame of the window while it was zoomed.
  QRect m_zoomedFrame;
  const QScreen* m_screen = nullptr;
  bool m_known = false;
  bool m_leaving = false;
  bool m_ended = false;
};

} // namespace

QRect fitFrameToScreens(const QRect& frame, const QList<QRect>& available, int preferred) {
  if (available.isEmpty() || !frame.isValid()) {
    return frame;
  }
  for (const QRect& area : available) {
    if (area.contains(frame)) {
      return frame;
    }
  }
  const QRect area = available.at(preferred >= 0 && preferred < available.size() ? preferred : 0);
  const int width = std::min(frame.width(), area.width());
  const int height = std::min(frame.height(), area.height());
  // The top left corner first: the title bar is on the screen also where
  // the window is larger than it.
  const int x = std::clamp(frame.x(), area.x(), area.x() + area.width() - width);
  const int y = std::clamp(frame.y(), area.y(), area.y() + area.height() - height);
  return QRect(x, y, width, height);
}

QList<ScreenArea> connectedScreenAreas() {
  QList<ScreenArea> result;
  for (const QScreen* screen : QGuiApplication::screens()) {
    result.append(ScreenArea{screen->name(), screen->availableGeometry()});
  }
  return result;
}

bool floatingFrameStays(const QRect& frame, const QString& screen, const QList<ScreenArea>& screens) {
  if (!frame.isValid()) {
    return false;
  }
  for (const ScreenArea& area : screens) {
    if ((screen.isEmpty() || area.name == screen) && area.available.contains(frame)) {
      return true;
    }
  }
  return false;
}

bool floatingPlaceStays(const QRect& frame, const QRect& geometry, const QString& screen,
                        const QList<ScreenArea>& screens) {
  if (floatingFrameStays(frame, screen, screens)) {
    return true;
  }
  if (!frame.isValid() || !geometry.isValid() || !frame.contains(geometry)) {
    return false;
  }
  // The widest side border: how far the frame may reach past the screen.
  const int border = std::max(geometry.left() - frame.left(), frame.right() - geometry.right());
  const QMargins reach(border, border, border, border);
  for (const ScreenArea& area : screens) {
    if ((screen.isEmpty() || area.name == screen) && area.available.contains(geometry) &&
        area.available.marginsAdded(reach).contains(frame)) {
      return true;
    }
  }
  return false;
}

QRect cascadedFrame(const QRect& from, const QSize& frameSize, int step, const QRect& available) {
  QPoint at = from.topLeft() + QPoint(step, step);
  if (available.isValid()) {
    if (at.x() + frameSize.width() > available.x() + available.width()) {
      at.setX(available.x());
    }
    if (at.y() + frameSize.height() > available.y() + available.height()) {
      at.setY(available.y());
    }
  }
  return QRect(at, frameSize);
}

bool frameMarginsFromText(const QString& text, QMargins& margins) {
  const QStringList parts = text.split(QLatin1Char(','));
  if (parts.size() != 4) {
    return false;
  }
  int values[4] = {0, 0, 0, 0};
  for (int i = 0; i < 4; ++i) {
    bool ok = false;
    values[i] = parts.at(i).trimmed().toInt(&ok);
    if (!ok || values[i] < 0 || values[i] > 500) {
      return false;
    }
  }
  margins = QMargins(values[0], values[1], values[2], values[3]);
  return true;
}

QString frameMarginsText(const QMargins& margins) {
  return QStringLiteral("%1,%2,%3,%4").arg(margins.left()).arg(margins.top()).arg(margins.right()).arg(margins.bottom());
}

WindowPlace savedWindowPlace(const QSettings& settings) {
  WindowPlace place;
  const QRect geometry = settings.value(QLatin1String(kGeometryKey)).toRect();
  if (geometry.width() < 1 || geometry.height() < 1 || geometry.width() > kLargest || geometry.height() > kLargest ||
      std::abs(geometry.x()) > kLargest || std::abs(geometry.y()) > kLargest) {
    return place;
  }
  place.geometry = geometry;
  // An INI file written by hand without quotes holds it as a list.
  const QVariant frame = settings.value(QLatin1String(kFrameKey));
  const QString frameText = frame.typeId() == QMetaType::QStringList ? frame.toStringList().join(QLatin1Char(','))
                                                                      : frame.toString();
  place.frameKnown = frameMarginsFromText(frameText, place.frame);
  place.screen = settings.value(QLatin1String(kScreenKey)).toString();
  place.maximized = settings.value(QLatin1String(kMaximizedKey), false).toBool();
  place.fullScreen = settings.value(QLatin1String(kFullScreenKey), false).toBool();
  return place;
}

void saveWindowPlace(QSettings& settings, const WindowPlace& place) {
  if (!place.valid()) {
    return;
  }
  settings.setValue(QLatin1String(kGeometryKey), place.geometry);
  if (place.frameKnown) {
    settings.setValue(QLatin1String(kFrameKey), frameMarginsText(place.frame));
  }
  settings.setValue(QLatin1String(kScreenKey), place.screen);
  settings.setValue(QLatin1String(kMaximizedKey), place.maximized);
  settings.setValue(QLatin1String(kFullScreenKey), place.fullScreen);
}

WindowPlace windowPlaceOf(const QWidget* window) {
  WindowPlace place;
  if (window == nullptr || !window->isWindow()) {
    return place;
  }
  const Qt::WindowStates state = window->windowState();
  if (state.testFlag(Qt::WindowMinimized)) {
    return place;
  }
  place.maximized = state.testFlag(Qt::WindowMaximized);
  place.fullScreen = state.testFlag(Qt::WindowFullScreen);
  const bool normal = !place.maximized && !place.fullScreen;
  place.geometry = normal ? window->geometry() : window->normalGeometry();
  if (!place.geometry.isValid()) {
    place.geometry = window->geometry();
  }
  if (normal && window->isVisible()) {
    const QRect frame = window->frameGeometry();
    const QRect inner = window->geometry();
    const QMargins margins(inner.left() - frame.left(), inner.top() - frame.top(), frame.right() - inner.right(),
                           frame.bottom() - inner.bottom());
    if (margins.left() >= 0 && margins.top() >= 0 && margins.right() >= 0 && margins.bottom() >= 0) {
      place.frame = margins;
      place.frameKnown = true;
    }
  }
  if (const QScreen* screen = window->screen()) {
    place.screen = screen->name();
  }
  return place;
}

void saveWindowPlace(const QWidget* window) {
  if (window == nullptr || !window->isWindow() || window->windowHandle() == nullptr) {
    return;
  }
  const WindowPlace place = windowPlaceOf(window);
  if (!place.valid()) {
    return;
  }
  QSettings settings;
  saveWindowPlace(settings, place);
  qInfo().noquote() << QStringLiteral("Window place saved: %1").arg(windowPlaceDescription(place));
}

RestoredStates restoredStates(const WindowPlace& place, bool beforeShow) {
  Qt::WindowStates state;
  if (place.maximized) {
    state |= Qt::WindowMaximized;
  }
  if (place.fullScreen) {
    state |= Qt::WindowFullScreen;
  }
  RestoredStates result;
  if (beforeShow && place.maximized && place.fullScreen) {
    // Full screen over a maximized window: maximized before the show, full
    // screen over it once shown, as F11 gives it. Both before the show
    // showed the window maximized (Qt's SW_SHOWMAXIMIZED), and with the
    // border in full screen (mitcad#4097) Qt then took the zoomed window,
    // its client area over the whole monitor and its border past it, for
    // maximized only: the full screen was lost (0.93.0 Windows gate,
    // app.ui-windows-window-place).
    result.beforeShow = Qt::WindowMaximized;
    result.afterShow = state;
  } else if (beforeShow) {
    result.beforeShow = state;
  } else {
    result.afterShow = state;
  }
  return result;
}

bool statesBeforeShow() {
#ifdef Q_OS_WIN
  return true;
#else
  return false;
#endif
}

void restoreWindowPlace(QWidget* window) {
  if (window == nullptr || !window->isWindow()) {
    return;
  }
  const WindowPlace saved = savedWindowPlace(QSettings());
  if (!saved.valid()) {
    const QSize size = startWindowSize();
    window->resize(size);
    qInfo().noquote() << QStringLiteral("Window place: none saved, %1x%2").arg(size.width()).arg(size.height());
    return;
  }
  const Screens screens = connectedScreens(saved.screen);
  const QMargins frame = saved.frameKnown ? saved.frame : kTypicalFrame;
  const QRect kept = saved.geometry.marginsAdded(frame);
  const QRect fitted = fitFrameToScreens(kept, screens.available, screens.named >= 0 ? screens.named : screens.primary);
  WindowPlace restored = saved;
  restored.geometry = innerOf(fitted, frame);
  window->setGeometry(restored.geometry);
  const Qt::WindowStates others =
      window->windowState() & ~(Qt::WindowMaximized | Qt::WindowFullScreen | Qt::WindowMinimized);
  // On Windows maximized and full screen before the show, at that place;
  // elsewhere once the window has shown there (restoredStates).
  RestoredStates states = restoredStates(saved, statesBeforeShow());
  if (present::diagSwitch("START_NORMAL") && (states.beforeShow | states.afterShow) != Qt::WindowStates()) {
    // A diagnosis of the window's presentation (mitcad#2874): never
    // maximized or full screen at the start.
    states = RestoredStates{};
    qInfo().noquote() << QStringLiteral("Window place: shown normal (MITCAD_DIAG_START_NORMAL)");
  }
  window->setWindowState(others | states.beforeShow);
  if (states.beforeShow == Qt::WindowStates(Qt::WindowMaximized)) {
    new NormalPlaceUnderMaximized(window);
  }
  if (states.afterShow != Qt::WindowStates()) {
    new StateAfterShow(window, states.afterShow);
  }
  QString detail = windowPlaceDescription(restored);
  if (fitted != kept) {
    detail += QStringLiteral(", moved onto the screen from %1").arg(rectText(saved.geometry));
  }
  qInfo().noquote() << QStringLiteral("Window place restored: %1").arg(detail);
}

void cascadeWindowPlace(QWidget* window, const QWidget* from) {
  if (window == nullptr || !window->isWindow()) {
    return;
  }
  if (from == nullptr || !from->isVisible()) {
    restoreWindowPlace(window);
    return;
  }
  // The window it opens from has the last place.
  saveWindowPlace(from);
  const WindowPlace current = windowPlaceOf(from);
  const WindowPlace saved = savedWindowPlace(QSettings());
  const QMargins frame = current.frameKnown ? current.frame : saved.frameKnown ? saved.frame : kTypicalFrame;
  const QSize size = current.valid() ? current.geometry.size()
                                     : saved.valid() ? saved.geometry.size() : startWindowSize();
  const QRect fromFrame = current.valid() && current.frameKnown
                              ? from->frameGeometry()
                              : (current.valid() ? current.geometry : from->geometry()).marginsAdded(frame);
  const int step = frame.top() >= 16 ? frame.top() : kCascadeStep;
  const Screens screens = connectedScreens(QString(), from->screen());
  const int preferred = screens.of >= 0 ? screens.of : screens.primary;
  QRect target = cascadedFrame(fromFrame, size.grownBy(frame), step, screens.available.value(preferred));
  target = fitFrameToScreens(target, screens.available, preferred);
  WindowPlace place;
  place.geometry = innerOf(target, frame);
  place.frame = frame;
  place.frameKnown = true;
  place.screen = current.screen;
  window->setGeometry(place.geometry);
  window->setWindowState(window->windowState() & ~(Qt::WindowMaximized | Qt::WindowFullScreen | Qt::WindowMinimized));
  qInfo().noquote() << QStringLiteral("Window place cascaded: %1").arg(windowPlaceDescription(place));
}

QString windowPlaceDescription(const WindowPlace& place) {
  QString text = rectText(place.geometry);
  if (place.frameKnown) {
    text += QStringLiteral(" (frame %1)").arg(frameMarginsText(place.frame));
  }
  if (!place.screen.isEmpty()) {
    text += QStringLiteral(" on %1").arg(place.screen);
  }
  text += place.fullScreen ? QStringLiteral(", full screen")
          : place.maximized ? QStringLiteral(", maximized")
                            : QStringLiteral(", normal");
  return text;
}

} // namespace mitcad
