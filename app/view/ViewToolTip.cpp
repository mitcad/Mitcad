// SPDX-License-Identifier: MIT
// The tooltips of the 3D view (mitcad#4105, ViewToolTip.hpp).
#include "ViewToolTip.hpp"

#include <QApplication>
#include <QDebug>
#include <QEvent>
#include <QObject>
#include <QPoint>
#include <QPointer>
#include <QRect>
#include <QString>
#include <QTimer>
#include <QToolTip>
#include <QWidget>
#include <QWindow>

#include <algorithm>
#include <vector>

#ifdef Q_OS_WIN
// The system's hit test for the UI tests (pressOverShownToolTip). After
// every other header, so that none of them meets windows.h's macros.
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#endif

namespace mitcad {

namespace {

// The window Qt shows a tooltip in (a QTipLabel, not public API).
bool isTipLabel(const QWidget* window) {
  return window->windowType() == Qt::ToolTip && window->inherits("QTipLabel");
}

// The picture of a tooltip Qt shows first where the system animates its
// tooltips (QRollEffect, which rolls it in: Windows' default; QAlphaWidget,
// which fades it in): a window of its own, of the tooltip type, for up to
// 150 ms. The tooltip's window is shown after it.
bool isTipPicture(const QWidget* window) {
  return window->windowType() == Qt::ToolTip && (window->inherits("QRollEffect") || window->inherits("QAlphaWidget"));
}

// The visible top-level widget of the tooltip type.
QWidget* shownTipWindow() {
  const QList<QWidget*> windows = QApplication::topLevelWidgets();
  for (QWidget* window : windows) {
    if (window->isVisible() && isTipLabel(window)) {
      return window;
    }
  }
  return nullptr;
}

// The window lets the pointer through to what is under it.
void letPointerThrough(const QWidget* tip) {
  if (QWindow* window = tip->windowHandle();
      window != nullptr && !window->flags().testFlag(Qt::WindowTransparentForInput)) {
    window->setFlag(Qt::WindowTransparentForInput, true);
  }
}

// How long a tooltip asked for may take to show its window: far above Qt's
// animation (at most 150 ms), also in a busy application.
constexpr int kTipWindowLimitMs = 2000;

// Lets the pointer through the windows of the tooltip being shown, each at
// its Show event: with an animation the tooltip's own window comes after
// its picture, when showViewToolTip has long returned (mitcad#6350: on
// Windows the flag was then never set, and the tooltip took the click). It
// listens from the request until the tooltip's own window shows.
class TipWindows : public QObject {
public:
  static TipWindows& instance() {
    static QPointer<TipWindows> windows;
    if (windows == nullptr) {
      windows = new TipWindows(qApp);
    }
    return *windows;
  }

  void listen() {
    if (!m_listening) {
      m_listening = true;
      qApp->installEventFilter(this);
    }
    m_limit.start(kTipWindowLimitMs);
  }

  void stop() {
    if (m_listening) {
      m_listening = false;
      qApp->removeEventFilter(this);
    }
    m_limit.stop();
  }

  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::Show && watched->isWidgetType()) {
      const auto* window = static_cast<const QWidget*>(watched);
      if (isTipPicture(window)) {
        letPointerThrough(window);
      } else if (isTipLabel(window)) {
        letPointerThrough(window);
        stop();
      }
    }
    return false;
  }

private:
  explicit TipWindows(QObject* parent) : QObject(parent) {
    m_limit.setSingleShot(true);
    connect(&m_limit, &QTimer::timeout, this, [this] { stop(); });
  }

  QTimer m_limit;
  bool m_listening = false;
};

} // namespace

void showViewToolTip(const QPoint& global, const QString& text, QWidget* view, const QRect& area) {
  if (text.isEmpty() || view == nullptr) {
    QToolTip::hideText();
    return;
  }
  QRect kept = area;
  if (kept.isEmpty()) {
    const QPoint at = view->mapFromGlobal(global);
    kept = QRect(at.x() - kViewToolTipPointerReach, at.y() - kViewToolTipPointerReach,
                 2 * kViewToolTipPointerReach + 1, 2 * kViewToolTipPointerReach + 1);
  }
  TipWindows::instance().listen();
  QToolTip::showText(global, text, view, kept);
  // The tip's window lets the pointer through: the platform gives a move,
  // a press and a release where the tip lies to the view under it (on
  // macOS the window ignores mouse events, on X11 its input area is empty,
  // on Windows it is transparent to hit tests). The press closes the tip
  // (Qt closes a tip on any press), and Qt closes it when the pointer
  // leaves `kept`. A new window is set as it shows (TipWindows), at once or
  // after its animation; a tip shown again reuses the window, which sends
  // no Show event: set here.
  const QWidget* tip = shownTipWindow();
  if (tip != nullptr) {
    letPointerThrough(tip);
    TipWindows::instance().stop();
  }
  const auto onOff = [](Qt::UIEffect effect) {
    return QApplication::isEffectEnabled(effect) ? QStringLiteral("on") : QStringLiteral("off");
  };
  const QString line = QStringLiteral("View tooltip asked for: its window %1 (animation: fade %2, roll %3)")
                           .arg(tip != nullptr ? QStringLiteral("shown at once") : QStringLiteral("to come"),
                                onOff(Qt::UI_FadeTooltip), onOff(Qt::UI_AnimateTooltip));
  static QString logged;
  if (line != logged) { // not at each move over an item
    logged = line;
    qDebug().noquote() << line;
  }
}

bool shownToolTipPassesPointer() {
  bool any = false;
  const QList<QWidget*> windows = QApplication::topLevelWidgets();
  for (const QWidget* window : windows) {
    if (!window->isVisible() || (!isTipLabel(window) && !isTipPicture(window))) {
      continue;
    }
    any = true;
    const QWindow* handle = window->windowHandle();
    if (handle == nullptr || !handle->flags().testFlag(Qt::WindowTransparentForInput)) {
      return false;
    }
  }
  return any;
}

#ifdef Q_OS_WIN
namespace {

// The window of MitCad the pointer meets at a point of the screen, found
// from what the system's hit test goes by: the windows' order, places and
// styles as the system has them. For a session without an input desktop
// (session 0, where the UI tests run over SSH): the system reports each of
// its windows invisible, and its own hit test passes over those. Qt says
// which windows are shown.
struct WindowAt {
  POINT at{};
  std::vector<HWND> shown;
  HWND found = nullptr;
};

// EnumWindows goes through the top-level windows from the topmost down.
BOOL CALLBACK findWindowAt(HWND hwnd, LPARAM data) {
  auto* search = reinterpret_cast<WindowAt*>(data);
  if (std::find(search->shown.begin(), search->shown.end(), hwnd) == search->shown.end()) {
    return TRUE;
  }
  RECT box{};
  if (GetWindowRect(hwnd, &box) == FALSE || PtInRect(&box, search->at) == FALSE) {
    return TRUE;
  }
  // The pointer goes through a window that is both layered and transparent.
  constexpr LONG_PTR through = WS_EX_LAYERED | WS_EX_TRANSPARENT;
  if ((GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & through) == through) {
    return TRUE;
  }
  search->found = hwnd;
  return FALSE;
}

HWND shownWindowAt(const POINT& at) {
  WindowAt search;
  search.at = at;
  const QList<QWidget*> windows = QApplication::topLevelWidgets();
  for (const QWidget* window : windows) {
    if (window->isVisible() && window->windowHandle() != nullptr) {
      search.shown.push_back(reinterpret_cast<HWND>(window->windowHandle()->winId()));
    }
  }
  EnumWindows(findWindowAt, reinterpret_cast<LPARAM>(&search));
  return search.found;
}

} // namespace
#endif

ToolTipPress pressOverShownToolTip(const QPoint& global, QWidget* window) {
  ToolTipPress press;
  QWidget* tip = shownTipWindow();
  if (tip == nullptr || !tip->geometry().contains(global)) {
    press.how = QStringLiteral("no tooltip there");
    return press;
  }
#ifdef Q_OS_WIN
  // The point in the system's pixels: the tip's own place there, and the
  // point's offset in it at the tip's pixel ratio.
  const auto tipWindow = reinterpret_cast<HWND>(tip->winId());
  RECT box{};
  GetWindowRect(tipWindow, &box);
  const QPoint local = tip->mapFromGlobal(global);
  const qreal ratio = tip->devicePixelRatioF();
  POINT at{};
  at.x = box.left + qRound(local.x() * ratio);
  at.y = box.top + qRound(local.y() * ratio);
  const LONG_PTR styles = GetWindowLongPtrW(tipWindow, GWL_EXSTYLE);
  const bool transparent = (styles & WS_EX_TRANSPARENT) != 0;
  const bool layered = (styles & WS_EX_LAYERED) != 0;
  // A layered window shows only with its attributes set (or drawn by
  // UpdateLayeredWindow): said in the log, not judged here.
  QString drawn = QStringLiteral("not layered");
  if (layered) {
    COLORREF key = 0;
    BYTE alpha = 0;
    DWORD attributes = 0;
    drawn = GetLayeredWindowAttributes(tipWindow, &key, &alpha, &attributes) != FALSE
                ? QStringLiteral("layered at alpha %1").arg(static_cast<int>(alpha))
                : QStringLiteral("layered without attributes");
  }
  const HWND hit = WindowFromPoint(at);
  HWND root = hit != nullptr ? GetAncestor(hit, GA_ROOT) : nullptr;
  const HWND under = window != nullptr ? reinterpret_cast<HWND>(window->window()->winId()) : nullptr;
  QString by = QStringLiteral("the system's hit test");
  if (root != tipWindow && root != under && under != nullptr && IsWindowVisible(under) == FALSE) {
    root = shownWindowAt(at);
    by = QStringLiteral("the windows' order and styles, as the system's hit test sees no window of this session");
  }
  press.how = QStringLiteral("%1; the tooltip's window %2, %3")
                  .arg(by,
                       transparent ? QStringLiteral("transparent to hit tests")
                                   : QStringLiteral("not transparent to hit tests"),
                       drawn);
  if (root == tipWindow) {
    press.goes = ToolTipPress::Goes::ToTip;
  } else if (under != nullptr && root == under) {
    press.goes = ToolTipPress::Goes::Through;
  } else {
    press.goes = ToolTipPress::Goes::Elsewhere;
    wchar_t name[256] = {};
    if (root != nullptr) {
      GetClassNameW(root, name, 256);
    }
    press.how += root != nullptr ? QStringLiteral("; the window found is of the class %1").arg(QString::fromWCharArray(name))
                                 : QStringLiteral("; no window found");
  }
#else
  const QWindow* handle = tip->windowHandle();
  const bool flagged = handle != nullptr && handle->flags().testFlag(Qt::WindowTransparentForInput);
  press.goes = flagged ? ToolTipPress::Goes::Through : ToolTipPress::Goes::ToTip;
  press.how = QStringLiteral("the tooltip window's input flag");
  static_cast<void>(window);
#endif
  return press;
}

} // namespace mitcad
