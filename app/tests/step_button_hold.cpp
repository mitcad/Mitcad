// SPDX-License-Identifier: MIT
// A value field's step buttons follow the press itself (mitcad#2873, GitHub
// mitcad/Mitcad#917: a pattern's Quantity ran away after a dozen clicks on
// its up arrow): on a quantity field of a window on the offscreen platform,
// rapid clicks (with the platform's double clicks among them) step once
// each and the value stays after the last one; a repeat that comes inside a
// wait of the press's event loop (a job computing holds the input back, the
// release with it) makes no step, and the release that comes after the
// wait ends the hold; a hold that is still held after such a wait goes on
// repeating until its release; a dialog that takes the mouse while the
// button is held stops the repeats although no release comes. Up and down
// alike.
#include "UnitTests.hpp"
#include "framework/ParameterField.hpp"
#include "framework/ParameterSuggest.hpp"

#include <cstdio>

#include <QApplication>
#include <QDialog>
#include <QEvent>
#include <QEventLoop>
#include <QJsonArray>
#include <QJsonObject>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPoint>
#include <QPointF>
#include <QProxyStyle>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QTimer>
#include <QWidget>
#include <QtLogging>

namespace {

// The step buttons' repeat delay and rate, shorter than the platform's
// (500 ms and 150 ms offscreen), so the holds below take a third of their
// time; the buttons read both from their own style.
constexpr int kRepeatDelayMs = 200;
constexpr int kRepeatRateMs = 50;

class QuickRepeatStyle : public QProxyStyle {
public:
  int styleHint(StyleHint hint, const QStyleOption* option = nullptr, const QWidget* widget = nullptr,
                QStyleHintReturn* returnData = nullptr) const override {
    if (hint == SH_SpinBox_ClickAutoRepeatThreshold) {
      return kRepeatDelayMs;
    }
    if (hint == SH_SpinBox_ClickAutoRepeatRate) {
      return kRepeatRateMs;
    }
    return QProxyStyle::styleHint(hint, option, widget, returnData);
  }
};

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "step_button_hold.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QStringList& holdLog() {
  static QStringList lines;
  return lines;
}

void keepHoldLog(QtMsgType, const QMessageLogContext&, const QString& message) {
  holdLog() << message;
}

void sendMouse(QWidget* widget, QEvent::Type type, const QPoint& at) {
  const QPointF local(at);
  const QPointF global(widget->mapToGlobal(at));
  const Qt::MouseButtons held = type == QEvent::MouseButtonRelease ? Qt::NoButton : Qt::LeftButton;
  QMouseEvent event(type, local, global, Qt::LeftButton, held, Qt::NoModifier);
  QApplication::sendEvent(widget, &event);
}

// The event loop run for `ms` milliseconds: inside a press's loop, a wait
// as a job's (the input held back until it ends).
void runFor(int ms) {
  QEventLoop loop;
  QTimer::singleShot(ms, &loop, &QEventLoop::quit);
  loop.exec();
}

// `call` run from an event loop of its own, as input comes from the
// application's loop, which then runs on for `after` milliseconds.
template <typename Call> void inLoop(Call call, int after) {
  QEventLoop loop;
  QTimer::singleShot(0, &loop, [&loop, &call, after] {
    call();
    QTimer::singleShot(after, &loop, &QEventLoop::quit);
  });
  loop.exec();
}

int quantity(const QLineEdit* edit) {
  bool ok = false;
  const int value = edit->text().trimmed().toInt(&ok);
  return ok ? value : -1;
}

int stepButtonHoldTests() {
  failures = 0;
  QuickRepeatStyle quickRepeat; // outlives the window, which does not own it
  QWidget window;
  window.resize(480, 200);
  setParameterSource(&window, {[] { return QJsonArray(); }, [](const QJsonObject&, QString*) { return true; },
                               [] { return QStringLiteral("mm"); }});
  auto* edit = new QLineEdit(&window);
  edit->setGeometry(20, 20, 200, 24);
  ParameterFieldOptions options;
  options.label = QStringLiteral("test step quantity");
  options.create = false;
  options.kind = ParameterKind::Unitless;
  options.steps = true;
  options.stepLimit.minimum = 1.0; // a pattern's quantity
  ParameterField* field = ParameterField::attach(edit, options);
  int edits = 0;
  QObject::connect(edit, &QLineEdit::textEdited, [&edits](const QString&) { ++edits; });
  edit->setText(QStringLiteral("4"));
  window.show();

  QWidget* buttons = field->stepButtons();
  CHECK(buttons != nullptr);
  if (buttons == nullptr) {
    return failures;
  }
  buttons->setStyle(&quickRepeat);
  const int delay = buttons->style()->styleHint(QStyle::SH_SpinBox_ClickAutoRepeatThreshold, nullptr, buttons);
  const int rate = buttons->style()->styleHint(QStyle::SH_SpinBox_ClickAutoRepeatRate, nullptr, buttons);
  CHECK(delay == kRepeatDelayMs && rate == kRepeatRateMs);
  const QtMessageHandler previous = qInstallMessageHandler(keepHoldLog);

  for (const bool up : {true, false}) {
    const QPoint at = ParameterField::stepButtonCentre(buttons, up);
    const int sign = up ? 1 : -1;
    edit->setText(QStringLiteral("40")); // room for every step down

    // Twelve rapid clicks: every second press a double click, as the
    // platform sends it. One step each, nothing after the last release.
    int start = quantity(edit);
    edits = 0;
    inLoop(
        [buttons, at] {
          for (int click = 0; click < 12; ++click) {
            sendMouse(buttons, click % 2 == 1 ? QEvent::MouseButtonDblClick : QEvent::MouseButtonPress, at);
            sendMouse(buttons, QEvent::MouseButtonRelease, at);
            runFor(5);
          }
        },
        delay + 3 * rate + 100);
    CHECK(quantity(edit) == start + sign * 12);
    CHECK(edits == 12);

    // A click whose release a wait holds back past the delay: the repeats
    // inside the wait make no step, the release after it ends the click.
    start = quantity(edit);
    int duringWait = -1;
    inLoop(
        [buttons, edit, at, delay, rate, &duringWait] {
          sendMouse(buttons, QEvent::MouseButtonPress, at);
          runFor(delay + 4 * rate + 100);
          duringWait = quantity(edit);
          QTimer::singleShot(0, buttons, [buttons, at] { sendMouse(buttons, QEvent::MouseButtonRelease, at); });
        },
        delay + 4 * rate + 100);
    CHECK(duringWait == start + sign);
    CHECK(quantity(edit) == start + sign);

    // A deliberate hold still held after such a wait repeats on until its
    // release, and not after it.
    start = quantity(edit);
    int afterWait = -1;
    inLoop(
        [buttons, edit, at, delay, rate, &afterWait] {
          sendMouse(buttons, QEvent::MouseButtonPress, at);
          runFor(delay + 2 * rate + 100);
          afterWait = quantity(edit);
          QTimer::singleShot(4 * rate + 100, buttons,
                             [buttons, at] { sendMouse(buttons, QEvent::MouseButtonRelease, at); });
        },
        delay + 6 * rate + 200);
    CHECK(afterWait == start + sign);
    const int held = quantity(edit);
    CHECK(up ? held > start + 1 : held < start - 1);
    const QString letGo = edit->text();
    runFor(3 * rate + 50);
    CHECK(edit->text() == letGo);

    // A dialog takes the mouse while the button is held: the repeats stop
    // although no release comes to the button.
    holdLog().clear();
    QDialog dialog(&window);
    dialog.setWindowModality(Qt::ApplicationModal);
    int whenShown = -1;
    inLoop(
        [buttons, at, delay, rate, &dialog, edit, &whenShown] {
          sendMouse(buttons, QEvent::MouseButtonPress, at);
          QTimer::singleShot(delay + 2 * rate + 50, &dialog, [&dialog, edit, &whenShown] {
            dialog.show();
            whenShown = quantity(edit);
          });
        },
        delay + 8 * rate + 200);
    CHECK(whenShown != -1 && quantity(edit) == whenShown);
    CHECK(holdLog().contains(QStringLiteral("Value field test step quantity: %1 button held stopped: a dialog took the "
                                            "mouse")
                                 .arg(up ? QStringLiteral("Up") : QStringLiteral("Down"))));
    dialog.hide();
    const QString stopped = edit->text();
    runFor(3 * rate + 50);
    CHECK(edit->text() == stopped);
    sendMouse(buttons, QEvent::MouseButtonRelease, at); // its late release changes nothing
    CHECK(edit->text() == stopped);
  }
  // Down to the quantity's minimum and no further, however often clicked.
  edit->setText(QStringLiteral("2"));
  const QPoint down = ParameterField::stepButtonCentre(buttons, false);
  inLoop(
      [buttons, down] {
        for (int click = 0; click < 4; ++click) {
          sendMouse(buttons, QEvent::MouseButtonPress, down);
          sendMouse(buttons, QEvent::MouseButtonRelease, down);
        }
      },
      delay + 2 * rate);
  CHECK(quantity(edit) == 1);
  qInstallMessageHandler(previous);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(stepButtonHoldTests);
