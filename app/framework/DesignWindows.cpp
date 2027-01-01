// SPDX-License-Identifier: MIT
#include "DesignWindows.hpp"

#include <algorithm>
#include <cstdlib>
#include <optional>
#include <utility>

#include <QApplication>
#include <QDialog>
#include <QObject>
#include <QVariant>
#include <QWidget>
#include <QWindow>

namespace mitcad {
namespace {

// The window's name for the log: set, it is a design's window.
constexpr char kLogName[] = "mitcadDesignWindow";
constexpr char kHidden[] = "mitcadHiddenWithDesign";
constexpr char kKept[] = "mitcadKeptVisible";
// Qt's own mark on the system window, which its platforms read at each show;
// WA_ShowWithoutActivating sets it only as the system window is made.
constexpr char kQuietShow[] = "_q_showWithoutActivating";

QString logName(const QWidget* window) { return window->property(kLogName).toString(); }

// Whether `window`, a top-level window, belongs to `page`.
// QWidget::isAncestorOf stops at a window.
bool belongsTo(const QWidget* window, const QWidget* page) {
  for (const QWidget* parent = window->parentWidget(); parent != nullptr; parent = parent->parentWidget()) {
    if (parent == page) {
      return true;
    }
  }
  return false;
}

qint64 areaOf(const QRect& rect) { return rect.isEmpty() ? 0 : qint64(rect.width()) * rect.height(); }

// `rect` moved into `available`; from its top left corner when it is larger.
QRect within(QRect rect, const QRect& available) {
  rect.moveLeft(std::max(available.left(), std::min(rect.left(), available.right() - rect.width() + 1)));
  rect.moveTop(std::max(available.top(), std::min(rect.top(), available.bottom() - rect.height() + 1)));
  return rect;
}

// Whether `rect` covers more than half of one of `others`, or is itself more
// than half over one.
bool covers(const QRect& rect, const QList<QRect>& others) {
  return std::any_of(others.begin(), others.end(), [&rect](const QRect& other) {
    return 2 * areaOf(rect.intersected(other)) > std::min(areaOf(rect), areaOf(other));
  });
}

} // namespace

void markDesignWindow(QWidget* window, const QString& name) { window->setProperty(kLogName, name); }

bool hiddenWithDesign(const QWidget* window) { return window != nullptr && window->property(kHidden).toBool(); }

void keepDesignWindow(QWidget* window, bool keep) { window->setProperty(kKept, keep ? QVariant(true) : QVariant()); }

bool designWindowKept(const QWidget* window) { return window != nullptr && window->property(kKept).toBool(); }

bool titleBarsClear(const QPoint& place, const QList<QRect>& others, int step) {
  return std::none_of(others.begin(), others.end(),
                      [&](const QRect& other) { return std::abs(other.top() - place.y()) < step; });
}

QPoint placeBeside(const QRect& window, const QList<QRect>& others, const QRect& available, int step) {
  if (!covers(window, others)) {
    return window.topLeft();
  }
  std::optional<QRect> best;
  qint64 least = 0;
  for (const QRect& other : others) {
    const QPoint places[] = {QPoint(other.right() + 1, other.top()), QPoint(other.left() - window.width(), other.top()),
                             QPoint(other.left(), other.bottom() + 1),
                             QPoint(other.left(), other.top() - window.height())};
    for (const QPoint& place : places) {
      const QRect rect = within(QRect(place, window.size()), available);
      if (covers(rect, others)) {
        continue;
      }
      qint64 covered = 0;
      for (const QRect& one : others) {
        covered += areaOf(rect.intersected(one));
      }
      if (!best || covered < least) {
        best = rect;
        least = covered;
      }
    }
  }
  if (best) {
    return best->topLeft();
  }
  // No room beside them: their title bars in sight.
  if (titleBarsClear(window.topLeft(), others, step)) {
    return window.topLeft();
  }
  for (const int direction : {step, -step}) {
    for (int i = 1; i <= 2 * others.size() + 1; ++i) {
      const QRect rect = within(window.translated(i * direction, i * direction), available);
      if (titleBarsClear(rect.topLeft(), others, step)) {
        return rect.topLeft();
      }
    }
  }
  return window.topLeft() + QPoint(step, step);
}

void closeDesignWindow(QWidget* window) {
  if (window == nullptr) {
    return;
  }
  window->setProperty(kHidden, QVariant());
  window->hide();
}

void showWithoutActivating(QWidget* window, const PresentWindow& present) {
  const bool quiet = window->testAttribute(Qt::WA_ShowWithoutActivating);
  window->setAttribute(Qt::WA_ShowWithoutActivating, true);
  if (QWindow* handle = window->windowHandle()) {
    handle->setProperty(kQuietShow, true);
  }
  present(window);
  // One presented natively is never on the screen itself; its presenter
  // keeps the attribute.
  if (window->testAttribute(Qt::WA_DontShowOnScreen)) {
    return;
  }
  window->raise();
  window->setAttribute(Qt::WA_ShowWithoutActivating, quiet);
  if (QWindow* handle = window->windowHandle()) {
    handle->setProperty(kQuietShow, quiet);
  }
}

QStringList DesignWindows::hide(const QWidget* page) {
  QStringList names;
  const QWidgetList windows = QApplication::topLevelWidgets();
  std::vector<QPointer<QWidget>> open;
  for (QWidget* window : windows) {
    if (window->isVisible() && !logName(window).isEmpty() && !designWindowKept(window) &&
        belongsTo(window, page)) {
      open.emplace_back(window);
    }
  }
  // In one order whatever Qt's list gives, for the log.
  std::sort(open.begin(), open.end(),
            [](const auto& one, const auto& other) { return logName(one) < logName(other); });
  for (const QPointer<QWidget>& window : open) {
    if (window.isNull() || !window->isVisible()) {
      continue; // gone as another one was hidden
    }
    Hidden hidden;
    hidden.window = window;
    hidden.place = window->pos();
    hidden.size = window->size();
    // Closed while it is hidden (a command of its design that ends with
    // it): it does not come back.
    if (auto* dialog = qobject_cast<QDialog*>(window.data())) {
      hidden.finished = QObject::connect(dialog, &QDialog::finished, dialog,
                                         [dialog] { dialog->setProperty(kHidden, QVariant()); });
    }
    names << logName(window);
    window->setProperty(kHidden, true); // before its hide event, which asks
    m_hidden.push_back(std::move(hidden));
    window->hide();
  }
  return names;
}

QStringList DesignWindows::show(const PresentWindow& present) {
  QStringList names;
  const std::vector<Hidden> hidden = std::exchange(m_hidden, {});
  for (const Hidden& one : hidden) {
    QObject::disconnect(one.finished);
    QWidget* window = one.window.data();
    if (window == nullptr || !hiddenWithDesign(window)) {
      continue; // closed meanwhile
    }
    window->setProperty(kHidden, QVariant());
    if (window->isVisible()) {
      continue; // opened meanwhile
    }
    // At the place it had: the system may place a window shown again anew,
    // and QDialog centers one that code or the user did not move.
    const bool moved = window->testAttribute(Qt::WA_Moved);
    if (!(window->windowState() & (Qt::WindowMaximized | Qt::WindowFullScreen | Qt::WindowMinimized)) &&
        !window->testAttribute(Qt::WA_DontShowOnScreen)) {
      window->resize(one.size);
      window->move(one.place);
    }
    showWithoutActivating(window, present);
    // Closed and opened again later, it is placed as before.
    if (!one.window.isNull()) {
      window->setAttribute(Qt::WA_Moved, moved);
      names << logName(window);
    }
  }
  return names;
}

} // namespace mitcad
