// SPDX-License-Identifier: MIT
#include "Application.hpp"

#include <exception>
#include <utility>

#include <QAbstractItemView>
#include <QAbstractSpinBox>
#include <QComboBox>
#include <QEvent>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLineEdit>
#include <QMetaEnum>
#include <QObject>
#include <QScopeGuard>
#include <QSlider>
#include <QVariant>
#include <QtGlobal>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "ModelBusy.hpp"
#include "UserText.hpp"

namespace mitcad {

namespace {

constexpr const char* kOwnFieldWheelHandling = "mitcadOwnFieldWheelHandling";

bool& assertDrops() {
  static bool on = true;
  return on;
}

Application::ErrorShown& errorShown() {
  static Application::ErrorShown shown;
  return shown;
}

// The quit events being delivered (a save question's event loop inside one
// can deliver another).
int& quitDepth() {
  static int depth = 0;
  return depth;
}

} // namespace

Application::Application(int& argc, char** argv) : QApplication(argc, argv) {
  installEventFilter(this);
}

bool Application::quitting() { return quitDepth() > 0; }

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
  const bool quit = event != nullptr && event->type() == QEvent::Quit;
  if (quit) {
    ++quitDepth();
  }
  const auto delivered = qScopeGuard([quit] {
    if (quit) {
      --quitDepth();
    }
  });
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
  } catch (const std::exception& error) {
    // The last resort (mitcad#4281: a model refusal out of Save ended the
    // application): logged and shown, the event dropped.
    const QString text = QString::fromUtf8(error.what());
    qCritical().noquote() << uncaughtErrorText(receiver, event, logname::text(text));
    if (event != nullptr && event->type() == QEvent::Close) {
      event->ignore(); // the window stays
    }
    if (errorShown()) {
      try {
        errorShown()(receiver, userText(text));
      } catch (const std::exception& shown) {
        qCritical().noquote() << QStringLiteral("The error could not be shown: %1")
                                     .arg(logname::text(QString::fromUtf8(shown.what())));
      }
    }
#ifndef QT_NO_DEBUG
    if (assertDrops()) {
      // Stop on the escaped exception in Debug. The terminate handler records
      // its dynamic type and what() while this catch is active.
      std::terminate();
    }
#endif
    return true;
  }
}

QString Application::uncaughtErrorText(const QObject* receiver, const QEvent* event, const QString& error) {
  return QStringLiteral("An error no handler caught dropped %1: %2").arg(eventText(receiver, event), error);
}

void Application::setErrorShown(ErrorShown shown) {
  errorShown() = std::move(shown);
}

QString Application::droppedInputText(const QObject* receiver, const QEvent* event) {
  return QStringLiteral("Input dropped while the model computes: %1").arg(eventText(receiver, event));
}

QString Application::eventText(const QObject* receiver, const QEvent* event) {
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
  return QStringLiteral("%1 on %2").arg(what, on);
}

void Application::assertOnDroppedInput(bool on) {
  assertDrops() = on;
}

} // namespace mitcad
