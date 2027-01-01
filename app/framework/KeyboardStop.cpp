// SPDX-License-Identifier: MIT
#include "KeyboardStop.hpp"

#include <QApplication>
#include <QDebug>
#include <QEvent>
#include <QFocusEvent>
#include <QKeyEvent>
#include <QLatin1String>
#include <QList>
#include <QMetaObject>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QVariant>
#include <QWidget>

namespace mitcad::keyboardstop {
namespace {

// The property of every button that follows the rule.
const char* const kStop = "mitcadKeyboardStop";
// The property of a button that the user gave the keyboard.
const char* const kGiven = "mitcadKeyboardGiven";

void logRefused(const QWidget* button, const char* why) {
  qDebug().noquote() << QStringLiteral("Keyboard stop %1: not taken, %2").arg(button->objectName(), QLatin1String(why));
}

// Follows the application's events for the buttons.
class Watch : public QObject {
public:
  static Watch* instance() {
    static QPointer<Watch> only;
    if (only.isNull()) {
      only = new Watch(qApp);
      qApp->installEventFilter(only.data());
    }
    return only.data();
  }

  // Whether the user's Tab or Shift+Tab is being handled: from its press
  // until the events after it. A field that goes hands the keyboard on with
  // the same focus reason, and only the key tells the two apart. (Qt's own
  // mark of it, Qt::WA_KeyboardFocusChange, stays on the window after the
  // first Tab in the older versions that MitCad builds with.)
  bool tabPressed() const { return m_tabPressed; }

  // Looks at each window's focus widget once the events under way are
  // handled: a button can be it without a focus event that focusIn could
  // refuse, and Return would be the button's (mitcad#8133).
  void settleLater() {
    if (m_settling) {
      return;
    }
    m_settling = true;
    QMetaObject::invokeMethod(
        this,
        [this] {
          m_settling = false;
          settle();
        },
        Qt::QueuedConnection);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    switch (event->type()) {
    case QEvent::KeyPress: {
      const int key = static_cast<const QKeyEvent*>(event)->key();
      const bool tab = key == Qt::Key_Tab || key == Qt::Key_Backtab;
      if (tab && !m_tabPressed) {
        QMetaObject::invokeMethod(
            this, [this] { m_tabPressed = false; }, Qt::QueuedConnection);
      }
      m_tabPressed = tab;
      break;
    }
    // What makes Qt hand the keyboard on without the user: a field or a
    // popup that goes, a window that becomes active.
    case QEvent::Hide:
    case QEvent::EnabledChange:
    case QEvent::WindowActivate:
      if (watched->isWidgetType()) {
        settleLater();
      }
      break;
    default:
      break;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  explicit Watch(QObject* parent) : QObject(parent) {}

  // Every window's, active or not: a card in a window of its own can lose its
  // field while another window or none is the active one.
  static void settle() {
    QList<QPointer<QWidget>> refused;
    const QWidgetList windows = QApplication::topLevelWidgets();
    for (const QWidget* window : windows) {
      QWidget* at = window->focusWidget();
      if (at != nullptr && at->property(kStop).toBool() && !at->property(kGiven).toBool()) {
        refused.append(at);
      }
    }
    // After the walk: what follows the keyboard may close a window.
    for (const QPointer<QWidget>& button : refused) {
      if (!button.isNull()) {
        logRefused(button, "its window's focus widget without the user");
        button->clearFocus();
      }
    }
  }

  bool m_tabPressed = false;
  bool m_settling = false;
};

} // namespace

void watch(QWidget* button) {
  button->setProperty(kStop, true);
  Watch::instance();
}

void give(QWidget* button) { button->setProperty(kGiven, true); }

void focusIn(QWidget* button, const QFocusEvent& event) {
  const char* refused = nullptr;
  if (!button->property(kGiven).toBool()) {
    switch (event.reason()) {
    case Qt::TabFocusReason:
    case Qt::BacktabFocusReason:
      refused = Watch::instance()->tabPressed() ? nullptr : "the field that had it went";
      break;
    case Qt::ActiveWindowFocusReason:
      refused = "its window became active";
      break;
    case Qt::PopupFocusReason:
      refused = "a popup closed";
      break;
    default:
      break;
    }
  }
  if (refused != nullptr) {
    button->clearFocus();
    logRefused(button, refused);
    Watch::instance()->settleLater();
    return;
  }
  give(button);
  qDebug().noquote() << QStringLiteral("Keyboard stop %1: has the keyboard").arg(button->objectName());
}

void focusOut(QWidget* button) {
  // Kept, never given here: a button that was refused is not the user's.
  button->setProperty(kGiven, button->property(kGiven).toBool() && button->window()->focusWidget() == button);
}

} // namespace mitcad::keyboardstop
