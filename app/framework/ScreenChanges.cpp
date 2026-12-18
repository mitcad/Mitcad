// SPDX-License-Identifier: MIT
#include "ScreenChanges.hpp"

#include "FitToScreen.hpp"

#include <algorithm>
#include <limits>

#include <QApplication>
#include <QDialog>
#include <QEvent>
#include <QGuiApplication>
#include <QLatin1String>
#include <QObject>
#include <QScreen>
#include <QSize>
#include <QString>
#include <QTimer>
#include <QVariant>
#include <QWidget>
#include <QtLogging>

namespace mitcad {
namespace {

// The dialog's property with the top-left it had when it was shown, or as
// placed again last.
const char* const kPlacedAt = "mitcadPlacedAt";
const char* const kWatcherName = "mitcadScreenChanges";

qint64 area(const QRect& rect) { return rect.isEmpty() ? 0 : qint64(rect.width()) * rect.height(); }

// How far a point is from a rectangle (0 inside), squared.
qint64 distance2(const QPoint& point, const QRect& rect) {
  const qint64 dx = point.x() < rect.left()    ? rect.left() - point.x()
                    : point.x() > rect.right() ? point.x() - rect.right()
                                               : 0;
  const qint64 dy = point.y() < rect.top()      ? rect.top() - point.y()
                    : point.y() > rect.bottom() ? point.y() - rect.bottom()
                                                : 0;
  return dx * dx + dy * dy;
}

QPoint middle(const QRect& rect) { return QPoint(rect.x() + rect.width() / 2, rect.y() + rect.height() / 2); }

// The screen a window belongs on: the one most of `rect` lies on, else the
// one nearest to its middle.
QRect screenFor(const QRect& rect, const QList<QRect>& screens) {
  QRect best;
  qint64 most = 0;
  for (const QRect& screen : screens) {
    const qint64 shared = area(screen.intersected(rect));
    if (shared > most) {
      most = shared;
      best = screen;
    }
  }
  if (most > 0) {
    return best;
  }
  qint64 nearest = std::numeric_limits<qint64>::max();
  for (const QRect& screen : screens) {
    const qint64 d = distance2(middle(rect), screen);
    if (d < nearest) {
      nearest = d;
      best = screen;
    }
  }
  return best;
}

// `top` moved so that a frame of `size` lies inside `screen` (its top-left
// corner first when it is larger).
QPoint inside(const QPoint& top, const QSize& size, const QRect& screen) {
  return QPoint(std::clamp(top.x(), screen.left(), std::max(screen.left(), screen.right() + 1 - size.width())),
                std::clamp(top.y(), screen.top(), std::max(screen.top(), screen.bottom() + 1 - size.height())));
}

bool normalState(const QWidget* window) {
  const Qt::WindowStates state = window->windowState();
  return !state.testFlag(Qt::WindowMaximized) && !state.testFlag(Qt::WindowFullScreen) &&
         !state.testFlag(Qt::WindowMinimized);
}

// Keeps where dialogs were placed when shown, and places the windows again
// a moment after the screens changed (one pass for a burst of changes).
class Watcher : public QObject {
public:
  explicit Watcher(QObject* parent) : QObject(parent) {
    setObjectName(QLatin1String(kWatcherName));
    m_again.setSingleShot(true);
    m_again.setInterval(0);
    connect(&m_again, &QTimer::timeout, this, [] { placeWindowsAgain(); });
    for (QScreen* screen : QGuiApplication::screens()) {
      watch(screen);
    }
    connect(qGuiApp, &QGuiApplication::screenAdded, this, [this](QScreen* screen) {
      watch(screen);
      m_again.start();
    });
    connect(qGuiApp, &QGuiApplication::screenRemoved, this, [this] { m_again.start(); });
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::Show) {
      auto* dialog = qobject_cast<QDialog*>(watched);
      if (dialog != nullptr && dialog->isWindow()) {
        dialog->setProperty(kPlacedAt, dialog->pos());
      }
    }
    return QObject::eventFilter(watched, event);
  }

private:
  void watch(QScreen* screen) {
    connect(screen, &QScreen::availableGeometryChanged, this, [this] { m_again.start(); });
  }

  QTimer m_again;
};

} // namespace

std::optional<QPoint> dialogPlaceAgain(const QRect& frame, const QRect& parent, const QList<QRect>& screens,
                                       bool moved) {
  if (screens.isEmpty() || frame.isEmpty()) {
    return std::nullopt;
  }
  const bool onScreen =
      std::any_of(screens.begin(), screens.end(), [&frame](const QRect& screen) { return screen.contains(frame); });
  if (moved && onScreen) {
    return std::nullopt;
  }
  // As QDialog places it: centred on its parent window, on that window's
  // screen; without a parent, on the screen it is (nearest) on.
  const bool hasParent = parent.isValid();
  const QRect screen = screenFor(hasParent ? parent : frame, screens);
  const QPoint centre = hasParent ? middle(parent) : middle(screen);
  const QPoint top =
      inside(QPoint(centre.x() - frame.width() / 2, centre.y() - frame.height() / 2), frame.size(), screen);
  if (top == frame.topLeft()) {
    return std::nullopt;
  }
  return top;
}

std::optional<QPoint> windowOntoScreen(const QRect& frame, const QList<QRect>& screens) {
  if (screens.isEmpty() || frame.isEmpty()) {
    return std::nullopt;
  }
  if (std::any_of(screens.begin(), screens.end(), [&frame](const QRect& screen) { return screen.intersects(frame); })) {
    return std::nullopt;
  }
  const QRect screen = screenFor(frame, screens);
  return inside(frame.topLeft(), frame.size(), screen);
}

void placeWindowsAgain(const QList<QRect>& screens) {
  QList<QRect> areas = screens;
  if (areas.isEmpty()) {
    for (const QScreen* screen : QGuiApplication::screens()) {
      if (!screen->availableGeometry().isEmpty()) {
        areas.append(screen->availableGeometry());
      }
    }
  }
  if (areas.isEmpty()) {
    return; // no screen now: the next change places them
  }
  const QWidgetList windows = QApplication::topLevelWidgets();
  int placed = 0;
  // The main windows first: dialogs are centred on them.
  for (QWidget* window : windows) {
    if (!window->isVisible() || window->windowType() != Qt::Window || qobject_cast<QDialog*>(window) != nullptr ||
        window->testAttribute(Qt::WA_DontShowOnScreen) || !normalState(window)) {
      continue;
    }
    if (const std::optional<QPoint> top = windowOntoScreen(window->frameGeometry(), areas)) {
      window->move(*top);
      ++placed;
    }
  }
  for (QWidget* window : windows) {
    auto* dialog = qobject_cast<QDialog*>(window);
    if (dialog == nullptr || !dialog->isVisible() || dialog->testAttribute(Qt::WA_DontShowOnScreen) ||
        !normalState(dialog)) {
      continue;
    }
    const QWidget* parent = dialog->parentWidget() != nullptr ? dialog->parentWidget()->window() : nullptr;
    const QRect parentFrame = parent != nullptr && parent->isVisible() ? parent->frameGeometry() : QRect();
    const QVariant placedAt = dialog->property(kPlacedAt);
    const bool moved = placedAt.isValid() && placedAt.toPoint() != dialog->pos();
    if (const std::optional<QPoint> top = dialogPlaceAgain(dialog->frameGeometry(), parentFrame, areas, moved)) {
      dialog->move(*top);
      dialog->setProperty(kPlacedAt, dialog->pos());
      ++placed;
    }
    // Inside its screen from now on, also when that screen's area changes.
    keepWindowOnScreen(dialog);
  }
  if (placed > 0) {
    qInfo().noquote() << QStringLiteral("Screens changed: %1 window(s) placed again").arg(placed);
  }
}

void followScreenChanges() {
  QCoreApplication* app = QCoreApplication::instance();
  if (qGuiApp == nullptr ||
      app->findChild<QObject*>(QLatin1String(kWatcherName), Qt::FindDirectChildrenOnly) != nullptr) {
    return;
  }
  app->installEventFilter(new Watcher(app));
}

} // namespace mitcad
