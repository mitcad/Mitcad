// SPDX-License-Identifier: MIT
#include "KeyboardStop.hpp"

#include <QApplication>
#include <QDebug>
#include <QEvent>
#include <QFocusEvent>
#include <QKeyEvent>
#include <QLatin1String>
#include <QMetaObject>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QVariant>
#include <QWidget>

namespace mitcad::keyboardstop {
namespace {

// The property of a button that the user gave the keyboard.
const char* const kGiven = "mitcadKeyboardGiven";

// Whether the user's Tab or Shift+Tab is being handled: from its press until
// the events after it. A field that goes hands the keyboard on with the same
// focus reason, and only the key tells the two apart. (Qt's own mark of it,
// Qt::WA_KeyboardFocusChange, stays on the window after the first Tab in the
// older versions that MitCad builds with.)
class TabPress : public QObject {
public:
  static TabPress* instance() {
    static QPointer<TabPress> only;
    if (only.isNull()) {
      only = new TabPress(qApp);
      qApp->installEventFilter(only.data());
    }
    return only.data();
  }

  bool pressed() const { return m_pressed; }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::KeyPress) {
      const int key = static_cast<const QKeyEvent*>(event)->key();
      const bool tab = key == Qt::Key_Tab || key == Qt::Key_Backtab;
      if (tab && !m_pressed) {
        QMetaObject::invokeMethod(
            this, [this] { m_pressed = false; }, Qt::QueuedConnection);
      }
      m_pressed = tab;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  explicit TabPress(QObject* parent) : QObject(parent) {}

  bool m_pressed = false;
};

} // namespace

void watch() { TabPress::instance(); }

void give(QWidget* button) { button->setProperty(kGiven, true); }

void focusIn(QWidget* button, const QFocusEvent& event) {
  const char* refused = nullptr;
  if (!button->property(kGiven).toBool()) {
    switch (event.reason()) {
    case Qt::TabFocusReason:
    case Qt::BacktabFocusReason:
      refused = TabPress::instance()->pressed() ? nullptr : "the field that had it went";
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
    qDebug().noquote() << QStringLiteral("Keyboard stop %1: not taken, %2")
                              .arg(button->objectName(), QLatin1String(refused));
    return;
  }
  give(button);
  qDebug().noquote() << QStringLiteral("Keyboard stop %1: has the keyboard").arg(button->objectName());
}

void focusOut(QWidget* button) { button->setProperty(kGiven, button->window()->focusWidget() == button); }

} // namespace mitcad::keyboardstop
