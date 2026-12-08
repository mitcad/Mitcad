// SPDX-License-Identifier: MIT
#include "Application.hpp"

#include <QAbstractItemView>
#include <QAbstractSpinBox>
#include <QComboBox>
#include <QEvent>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLineEdit>
#include <QMetaEnum>
#include <QObject>
#include <QSlider>
#include <QVariant>
#include <QtGlobal>
#include <QtLogging>

#include "ModelBusy.hpp"

namespace mitcad {

namespace {

constexpr const char* kOwnFieldWheelHandling = "mitcadOwnFieldWheelHandling";

bool& assertDrops() {
  static bool on = true;
  return on;
}

} // namespace

Application::Application(int& argc, char** argv) : QApplication(argc, argv) {
  installEventFilter(this);
}

void Application::keepFieldWheelHandling(QWidget& widget) {
  widget.setProperty(kOwnFieldWheelHandling, true);
}

bool Application::eventFilter(QObject* receiver, QEvent* event) {
  const QEvent::Type type = event->type();
  if (type != QEvent::Polish && type != QEvent::Wheel) {
    return false;
  }
  auto* field = qobject_cast<QWidget*>(receiver);
  if (type == QEvent::Wheel) {
    // An editable combo box or spin box can receive the wheel on its line
    // edit first. The popup's item view is a separate receiver.
    if (auto* edit = qobject_cast<QLineEdit*>(field)) {
      field = edit->parentWidget();
    }
  }
  auto* combo = qobject_cast<QComboBox*>(field);
  if (combo == nullptr && qobject_cast<QAbstractSpinBox*>(field) == nullptr &&
      qobject_cast<QSlider*>(field) == nullptr) {
    return false;
  }
  for (const QWidget* parent = field; parent != nullptr; parent = parent->parentWidget()) {
    if (parent->property(kOwnFieldWheelHandling).toBool()) {
      return false;
    }
  }
  if (type == QEvent::Polish) {
    // Qt can give a field WheelFocus before delivering a native scroll.
    // Keep click and Tab focus, so the first wheel over an idle field
    // cannot make that field start editing.
    if (field->focusPolicy() == Qt::WheelFocus) {
      field->setFocusPolicy(Qt::StrongFocus);
    }
    return false;
  }
  if (combo != nullptr ? combo->view()->isVisible() : field->hasFocus()) {
    return false;
  }
  // The Windows session 0 UI tests choose with the wheel, as in a command
  // panel (MITCAD_TEST_WHEEL_CHOOSES=1, tools/ui-windows-lib.ps1): there a
  // drop-down's list closes as soon as it opens.
  static const bool wheelChooses = qEnvironmentVariableIntValue("MITCAD_TEST_WHEEL_CHOOSES") == 1;
  if (wheelChooses) {
    return false;
  }
  // As in the command panel, skip the widget handler while leaving the
  // wheel unaccepted. Qt can deliver it to the scrolling ancestor.
  event->ignore();
  return true;
}

bool Application::notify(QObject* receiver, QEvent* event) {
  try {
    return QApplication::notify(receiver, event);
  } catch (const ModelBusy&) {
    // Read while a job computes the model (mitcad#1360): the event is
    // dropped instead of ending the application.
    qWarning().noquote() << droppedInputText(receiver, event);
    if (event != nullptr && event->type() == QEvent::Close) {
      event->ignore(); // the window stays
    }
#ifndef QT_NO_DEBUG
    if (assertDrops()) {
      Q_ASSERT_X(false, "Application::notify", "a ModelBusy escaped an event handler");
    }
#endif
    return true;
  }
}

QString Application::droppedInputText(const QObject* receiver, const QEvent* event) {
  QString what = QStringLiteral("no event");
  if (event != nullptr) {
    const char* name = QMetaEnum::fromType<QEvent::Type>().valueToKey(static_cast<int>(event->type()));
    what = name != nullptr ? QString::fromLatin1(name)
                           : QStringLiteral("event %1").arg(static_cast<int>(event->type()));
    const QEvent::Type type = event->type();
    if (type == QEvent::KeyPress || type == QEvent::KeyRelease || type == QEvent::ShortcutOverride) {
      const auto* key = static_cast<const QKeyEvent*>(event);
      // A modifier's own key by its name alone ("Shift", not "Shift+Shift").
      const int code = key->key();
      const bool modifier =
          code == Qt::Key_Shift || code == Qt::Key_Control || code == Qt::Key_Alt || code == Qt::Key_Meta;
      const QKeySequence sequence = modifier ? QKeySequence(code) : QKeySequence(key->keyCombination());
      const QString pressed = sequence.toString(QKeySequence::PortableText);
      if (!pressed.isEmpty()) {
        what += QLatin1Char(' ') + pressed;
      }
    }
  }
  QString on = QStringLiteral("nothing");
  if (receiver != nullptr) {
    on = QString::fromLatin1(receiver->metaObject()->className());
    if (!receiver->objectName().isEmpty()) {
      on += QLatin1Char(' ') + receiver->objectName();
    }
  }
  return QStringLiteral("Input dropped while the model computes: %1 on %2").arg(what, on);
}

void Application::assertOnDroppedInput(bool on) {
  assertDrops() = on;
}

} // namespace mitcad
