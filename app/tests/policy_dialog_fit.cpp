// SPDX-License-Identifier: MIT
// Design Policy on a screen too low for its settings (GitHub
// mitcad/Mitcad#2121: OK below the taskbar, the explanations cut): the
// window within the screen, the settings scrolling above OK and Cancel,
// every explanation whole; the control the keyboard comes to and a new
// refusal scrolled into sight; on a tall screen everything without a scroll
// bar. The dialog itself on answers of the test's own, Qt's offscreen
// platform.
#include "UnitTests.hpp"

#include <cstdio>

#include <QApplication>
#include <QCheckBox>
#include <QCoreApplication>
#include <QDialogButtonBox>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QGuiApplication>
#include <QJsonObject>
#include <QLabel>
#include <QList>
#include <QPoint>
#include <QPushButton>
#include <QRect>
#include <QScreen>
#include <QScrollArea>
#include <QScrollBar>
#include <QSize>
#include <QString>
#include <QWidget>

#include "browser/PolicyDialog.hpp"
#include "files/NewDesignPreset.hpp"
#include "framework/FitToScreen.hpp"

namespace mitcad {

// The model's check of own presets (files/OwnDesignPresets.cpp) needs the
// bridge, which test_app does not link; no preset is saved here.
bool storeOwnDesignPresets(const QList<OwnDesignPreset>& presets, QString* /*error*/) {
  writeOwnDesignPresets(presets);
  return true;
}

} // namespace mitcad

namespace {

int failures = 0;

void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "policy_dialog_fit.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

// The `policy` query for a Hybrid root; a project's policy refuses Drawings
// only.
QJsonObject answer(const QJsonObject& query) {
  QJsonObject policy = query.value(QStringLiteral("policy")).toObject();
  if (policy.isEmpty()) {
    for (const char* key : {"sketches", "features", "components", "attach_to_others", "attachments_from_others",
                            "first_sketch_attaches", "first_sketch_attachments_from_others", "reference_others",
                            "references_from_others"}) {
      policy.insert(QLatin1String(key), true);
    }
    policy.insert(QStringLiteral("drawing_only"), false);
    policy.insert(QStringLiteral("movement"), QStringLiteral("free"));
  }
  QJsonObject report{{QStringLiteral("name"), QStringLiteral("Root")}};
  if (policy.value(QStringLiteral("drawing_only")).toBool()) {
    report.insert(QStringLiteral("project_policy"),
                  QJsonObject{{QStringLiteral("refusal"),
                               QStringLiteral("The project's design policy allows Hybrid only for the root.")}});
  }
  policy.insert(QStringLiteral("preset"), QStringLiteral("hybrid"));
  report.insert(QStringLiteral("policy"), policy);
  return report;
}

// Turns the event loop until `done`, 5 s at most.
template <typename Done>
bool waitFor(Done done) {
  QElapsedTimer clock;
  clock.start();
  do {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    if (done()) {
      return true;
    }
  } while (clock.elapsed() < 5000);
  return false;
}

QRect placeIn(const QWidget* ancestor, const QWidget* widget) {
  return QRect(widget->mapTo(ancestor, QPoint(0, 0)), widget->size());
}

bool inSight(const QScrollArea* scroll, const QWidget* widget) {
  return widget->isVisible() && scroll->viewport()->rect().contains(placeIn(scroll->viewport(), widget));
}

// The window within `room`, OK and Cancel whole in it below the settings,
// each wrapped text at its full height, nothing to scroll sideways.
void expectFits(const QWidget& dialog, const QScrollArea* scroll, const QRect& room, int line) {
  check(room.contains(dialog.frameGeometry()), "the window within the screen", line);
  const auto* box = dialog.findChild<QDialogButtonBox*>();
  for (const auto standard : {QDialogButtonBox::Ok, QDialogButtonBox::Cancel}) {
    const QPushButton* button = box != nullptr ? box->button(standard) : nullptr;
    check(button != nullptr && button->isVisible() && dialog.rect().contains(placeIn(&dialog, button)) &&
              !scroll->isAncestorOf(button),
          "OK and Cancel whole in the window, outside the settings", line);
  }
  int texts = 0;
  for (const QLabel* label : dialog.findChildren<QLabel*>()) {
    if (label->wordWrap() && label->isVisible()) {
      ++texts;
      check(label->height() >= label->heightForWidth(label->width()), "an explanation at its full height", line);
    }
  }
  check(texts >= 11, "the ten settings' explanations and Movement's", line);
  check(!scroll->horizontalScrollBar()->isVisible(), "nothing to scroll sideways", line);
}

enum class Room { Reported, Low, Tall };

void onAScreen(const QSize& size, Room kind) {
  const QScreen* screen = QGuiApplication::primaryScreen();
  const QRect room(screen != nullptr ? screen->availableGeometry().topLeft() : QPoint(), size);
  mitcad::setScreenRoomForTests(room);
  mitcad::PolicyDialog dialog(answer, QStringLiteral("root"));
  const auto* scroll = dialog.findChild<QScrollArea*>(QStringLiteral("policySettings"));
  CHECK(scroll != nullptr);
  if (scroll == nullptr) {
    return;
  }
  dialog.show();
  dialog.activateWindow();
  CHECK(waitFor([&dialog] { return QApplication::activeWindow() == &dialog; }));
  // Some platforms tell the window's frame a moment after it is shown.
  CHECK(waitFor([&] { return room.contains(dialog.frameGeometry()); }));
  expectFits(dialog, scroll, room, __LINE__);
  // The scroll bar is there when the whole form is taller than the screen,
  // and only then. At 1032 pixels that is up to the platform's font.
  const QSize frame = dialog.frameGeometry().size() - dialog.size();
  const bool taller = dialog.sizeHint().height() > room.height() - frame.height();
  CHECK(scroll->verticalScrollBar()->isVisible() == taller);
  if (kind == Room::Tall) {
    CHECK(!taller);
    CHECK(inSight(scroll, scroll->widget()));
  }
  if (kind != Room::Low) {
    return;
  }
  CHECK(taller);

  // The keyboard comes to a row below the fold.
  auto* movement = dialog.findChild<QWidget*>(QStringLiteral("policyMovement"));
  const QList<QCheckBox*> boxes = dialog.findChildren<QCheckBox*>();
  CHECK(movement != nullptr && boxes.size() == 10);
  if (movement == nullptr || boxes.size() != 10) {
    return;
  }
  boxes.front()->setFocus(Qt::OtherFocusReason);
  CHECK(!inSight(scroll, movement));
  movement->setFocus(Qt::ShortcutFocusReason);
  CHECK(waitFor([&] { return inSight(scroll, movement); }));

  // A refusal, below the settings, comes into sight.
  boxes.front()->setFocus(Qt::OtherFocusReason);
  scroll->verticalScrollBar()->setValue(0);
  const auto* message = dialog.findChild<QLabel*>(QStringLiteral("policyMessage"));
  CHECK(message != nullptr && !message->isVisible());
  if (message == nullptr) {
    return;
  }
  boxes.at(3)->click(); // Drawings only
  CHECK(waitFor([&] { return inSight(scroll, message); }));
  expectFits(dialog, scroll, room, __LINE__);
}

} // namespace

int policyDialogFitTests() {
  failures = 0;
  // 1920 x 1080 less a taskbar, as reported.
  onAScreen(QSize(1920, 1032), Room::Reported);
  onAScreen(QSize(1366, 728), Room::Low);
  onAScreen(QSize(1920, 1600), Room::Tall);
  mitcad::setScreenRoomForTests(QRect());
  return failures;
}
MITCAD_UNIT_TEST(policyDialogFitTests);
