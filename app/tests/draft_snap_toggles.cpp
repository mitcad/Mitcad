// SPDX-License-Identifier: MIT
// The 2D drafting snap toggles (owner's decisions of 14.12.2026,
// drawings/DraftSnapToggles): F3, F8, F10 and F11 turn Snaps, Ortho, Polar
// and Tracking while a drafting space has the keys, their shortcut offer
// taken (F11's Full Screen gives way there), with no modifier only; the
// buttons show the drawing's settings and a click asks for the state it
// shows; a key asks for the other state of the one shown. The model's side
// is tested in core/model-tests/api/src/drafting_snap_4738_tests.rs.
#include "UnitTests.hpp"
#include "drawings/DraftSnapToggles.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QJsonObject>
#include <QKeyEvent>
#include <QLineEdit>
#include <QStringList>
#include <QToolButton>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "draft_snap_toggles.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A key's shortcut offer and press on `target`, as the platform sends them:
// whether the offer was taken, and whether the press reached the target.
struct Sent {
  bool offerTaken = false;
  bool pressTaken = false;
};

Sent sendKey(QWidget* target, int key, Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  Sent sent;
  QKeyEvent offer(QEvent::ShortcutOverride, key, modifiers);
  offer.ignore();
  QCoreApplication::sendEvent(target, &offer);
  sent.offerTaken = offer.isAccepted();
  QKeyEvent press(QEvent::KeyPress, key, modifiers);
  press.ignore();
  sent.pressTaken = QCoreApplication::sendEvent(target, &press) && press.isAccepted();
  QKeyEvent release(QEvent::KeyRelease, key, modifiers);
  QCoreApplication::sendEvent(target, &release);
  return sent;
}

} // namespace

int draftSnapTogglesTests() {
  failures = 0;
  // The keys and the settings' fields.
  CHECK(DraftSnapToggles::toggleOfKey(Qt::Key_F3, Qt::NoModifier) == DraftSnapToggles::Snaps);
  CHECK(DraftSnapToggles::toggleOfKey(Qt::Key_F8, Qt::NoModifier) == DraftSnapToggles::Ortho);
  CHECK(DraftSnapToggles::toggleOfKey(Qt::Key_F10, Qt::NoModifier) == DraftSnapToggles::Polar);
  CHECK(DraftSnapToggles::toggleOfKey(Qt::Key_F11, Qt::NoModifier) == DraftSnapToggles::Tracking);
  CHECK(DraftSnapToggles::toggleOfKey(Qt::Key_F3, Qt::ShiftModifier) == -1);
  CHECK(DraftSnapToggles::toggleOfKey(Qt::Key_F10, Qt::ShiftModifier) == -1); // the context menu's
  CHECK(DraftSnapToggles::toggleOfKey(Qt::Key_F2, Qt::NoModifier) == -1);
  CHECK(DraftSnapToggles::settingKey(DraftSnapToggles::Snaps) == QStringLiteral("object_snaps"));
  CHECK(DraftSnapToggles::settingKey(DraftSnapToggles::Ortho) == QStringLiteral("ortho"));
  CHECK(DraftSnapToggles::settingKey(DraftSnapToggles::Polar) == QStringLiteral("polar"));
  CHECK(DraftSnapToggles::settingKey(DraftSnapToggles::Tracking) == QStringLiteral("tracking"));
  CHECK(DraftSnapToggles::keyName(DraftSnapToggles::Tracking) == QStringLiteral("F11"));
  CHECK(DraftSnapToggles::settingKey(7).isEmpty());

  DraftSnapToggles toggles;
  QStringList asked;
  QObject::connect(&toggles, &DraftSnapToggles::turnAsked, [&asked](const QString& key, bool on, const QString& by) {
    asked << QStringLiteral("%1 %2 %3").arg(key, on ? QStringLiteral("on") : QStringLiteral("off"), by);
  });

  // The drawing's settings shown, asking for nothing.
  toggles.setSettings(QJsonObject{{QStringLiteral("object_snaps"), true},
                                  {QStringLiteral("ortho"), false},
                                  {QStringLiteral("polar"), true},
                                  {QStringLiteral("tracking"), true},
                                  {QStringLiteral("polar_angle"), 1.5707963267948966}});
  CHECK(toggles.isOn(DraftSnapToggles::Snaps) && !toggles.isOn(DraftSnapToggles::Ortho) &&
        toggles.isOn(DraftSnapToggles::Polar) && toggles.isOn(DraftSnapToggles::Tracking));
  CHECK(toggles.stateText() == QStringLiteral("Snaps on, Ortho off, Polar on, Tracking on"));
  CHECK(asked.isEmpty());
  CHECK(toggles.button(DraftSnapToggles::Ortho)->isCheckable());
  CHECK(toggles.button(DraftSnapToggles::Snaps)->toolTip().contains(QStringLiteral("(F3)")));
  CHECK(toggles.button(DraftSnapToggles::Snaps)->toolTip().size() <= 100);
  CHECK(toggles.button(DraftSnapToggles::Ortho)->toolTip().size() <= 100);

  // The keys on a drafting space: F3 asks for the snaps off, F8 for ortho
  // on; F11's offer is taken, so the window's Full Screen does not run.
  QLineEdit space;
  toggles.takeKeysOf(&space);
  Sent sent = sendKey(&space, Qt::Key_F3);
  CHECK(sent.offerTaken && sent.pressTaken);
  sent = sendKey(&space, Qt::Key_F8);
  CHECK(sent.offerTaken);
  sent = sendKey(&space, Qt::Key_F11);
  CHECK(sent.offerTaken);
  CHECK(asked == QStringList({QStringLiteral("object_snaps off F3"), QStringLiteral("ortho on F8"),
                              QStringLiteral("tracking off F11")}));
  asked.clear();
  // With a modifier, or another key: the space's own, no toggle turned.
  sendKey(&space, Qt::Key_F3, Qt::ControlModifier);
  sendKey(&space, Qt::Key_A);
  CHECK(asked.isEmpty());

  // A click asks for the state the button shows; the drawing's answer
  // settles it.
  toggles.button(DraftSnapToggles::Polar)->click();
  CHECK(asked == QStringList({QStringLiteral("polar off button")}));
  toggles.setSettings(QJsonObject{{QStringLiteral("polar"), true}});
  CHECK(toggles.isOn(DraftSnapToggles::Polar));
  return failures;
}
MITCAD_UNIT_TEST(draftSnapTogglesTests);
