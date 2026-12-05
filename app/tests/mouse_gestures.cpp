// SPDX-License-Identifier: MIT
// Mouse gestures (mitcad#3225, GitHub mitcad/Mitcad#968;
// view/MouseGestures.hpp): the eight directions of a drag; which right drag
// is the gesture in each navigation scheme, the camera's drags first (a
// Custom table that binds both leaves none, and a scheme chosen after Custom
// decides again); a gesture from the right press to its release (a still
// click, an unassigned or interrupted gesture, a release back at the press
// give nothing, another button or a move without the right button cut it
// off, a press with other keys or while the view is busy arms nothing);
// the settings saved and read again as a restart reads them (two directions
// assigned, the others no key); Preferences › Navigation's Mouse Gestures
// tab (off and unassigned at first, the switch enabling the directions'
// choices, a choice applied to the page's settings, the line that says which
// drag is the gesture following the scheme); and the guide (the command the
// release runs named under the pointer, one not available now said in
// words, nothing for an unassigned direction).
#include "UnitTests.hpp"

#include <cstdio>
#include <memory>

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QLabel>
#include <QSettings>
#include <QTabWidget>
#include <QTemporaryDir>
#include <QWidget>

#include "view/MouseGestureGuide.hpp"
#include "view/MouseGestures.hpp"
#include "view/NavigationPreferences.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "mouse_gestures.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

using namespace mitcad;

// Gestures on with the right and the up direction assigned.
NavigationSettings withGestures(NavigationScheme scheme) {
  NavigationSettings settings;
  settings.scheme = scheme;
  settings.gestures.enabled = true;
  settings.gestures.commands[0] = QStringLiteral("view.top");
  settings.gestures.commands[2] = QStringLiteral("view.front");
  return settings;
}

void directions() {
  CHECK(mouseGestureDirectionOf({40, 0}) == 0);
  CHECK(mouseGestureDirectionOf({30, -30}) == 1);
  CHECK(mouseGestureDirectionOf({0, -40}) == 2);
  CHECK(mouseGestureDirectionOf({-30, -30}) == 3);
  CHECK(mouseGestureDirectionOf({-40, 0}) == 4);
  CHECK(mouseGestureDirectionOf({-30, 30}) == 5);
  CHECK(mouseGestureDirectionOf({0, 40}) == 6);
  CHECK(mouseGestureDirectionOf({30, 30}) == 7);
  // Each direction is 45° wide: 20° above the right is still the right,
  // 25° is up right.
  CHECK(mouseGestureDirectionOf({40, -14.5}) == 0);
  CHECK(mouseGestureDirectionOf({40, -18.7}) == 1);
  CHECK(mouseGestureDirectionOf({-40, 1}) == 4);
  CHECK(mouseGestureDirectionOf({-40, -1}) == 4);
  CHECK(QLatin1String(mouseGestureDirectionId(1)) == QLatin1String("up-right"));
  CHECK(QLatin1String(mouseGestureDirectionId(7)) == QLatin1String("down-right"));
  CHECK(mouseGestureDirectionName(6) == QStringLiteral("Down"));
  CHECK(mouseGestureDirectionName(8).isEmpty() && QLatin1String(mouseGestureDirectionId(-1)).size() == 0);
}

void keysBySchemes() {
  // Off, or on with no direction assigned: no gesture in any scheme.
  NavigationSettings off;
  CHECK(!off.gestures.enabled && !off.gestures.anyAssigned());
  CHECK(!mouseGestureKeys(off));
  NavigationSettings unassigned;
  unassigned.gestures.enabled = true;
  CHECK(!mouseGestureKeys(unassigned));
  NavigationSettings assignedOff = withGestures(NavigationScheme::MiddlePan);
  assignedOff.gestures.enabled = false;
  CHECK(!mouseGestureKeys(assignedOff));
  // The plain right drag where the scheme leaves it free.
  for (const NavigationScheme scheme : {NavigationScheme::MiddlePan, NavigationScheme::MiddlePanF4,
                                        NavigationScheme::AltButtons, NavigationScheme::MiddleOrbit,
                                        NavigationScheme::MiddleRightOrbit, NavigationScheme::MiddleRightTapZoom}) {
    const auto keys = mouseGestureKeys(withGestures(scheme));
    CHECK(keys && *keys == Qt::NoModifier);
  }
  // Ctrl + right drag where the right drag orbits; the right drag still orbits.
  for (const NavigationScheme scheme : {NavigationScheme::RightOrbit, NavigationScheme::Trackpad,
                                        NavigationScheme::TrackpadShift, NavigationScheme::PointerMove}) {
    const NavigationSettings settings = withGestures(scheme);
    const auto keys = mouseGestureKeys(settings);
    CHECK(keys && *keys == Qt::ControlModifier);
    CHECK(navigationAction(settings, NavigationInput::RightButton, Qt::NoModifier) == NavigationAction::Orbit);
  }
  // A Custom table that binds both: the camera's drags come first.
  NavigationSettings custom = withGestures(NavigationScheme::Custom);
  custom.customBindings = navigationBindings(NavigationScheme::RightOrbit);
  {
    const auto keys = mouseGestureKeys(custom);
    CHECK(keys && *keys == Qt::ControlModifier);
  }
  for (auto& binding : custom.customBindings) {
    if (binding.input == NavigationInput::RightButton && binding.modifiers == Qt::ControlModifier) {
      binding.action = NavigationAction::Pan;
    }
  }
  CHECK(navigationAction(custom, NavigationInput::RightButton, Qt::ControlModifier) == NavigationAction::Pan);
  CHECK(!mouseGestureKeys(custom));
  // The scheme chosen after Custom decides again.
  NavigationSettings switched = custom;
  switched.scheme = NavigationScheme::MiddlePan;
  {
    const auto keys = mouseGestureKeys(switched);
    CHECK(keys && *keys == Qt::NoModifier);
  }
  switched.scheme = NavigationScheme::RightOrbit;
  {
    const auto keys = mouseGestureKeys(switched);
    CHECK(keys && *keys == Qt::ControlModifier);
  }
}

void tracker() {
  const std::optional<Qt::KeyboardModifiers> plain = Qt::KeyboardModifiers(Qt::NoModifier);
  const std::optional<Qt::KeyboardModifiers> ctrl = Qt::KeyboardModifiers(Qt::ControlModifier);
  const QPointF at(100, 100);
  // A drag to the right and up: past the click distance the guide shows,
  // the release gives the direction once.
  {
    MouseGestureTracker gesture(4.0, 16.0);
    CHECK(gesture.press(Qt::RightButton, Qt::RightButton, Qt::NoModifier, plain, true, at));
    CHECK(gesture.armed() && !gesture.dragging());
    CHECK(!gesture.move(at + QPointF(3, 0), Qt::RightButton) && gesture.armed());
    CHECK(gesture.move(at + QPointF(10, 0), Qt::RightButton) && gesture.dragging());
    CHECK(!gesture.pointed()); // nearer than the reach
    CHECK(gesture.move(at + QPointF(60, 2), Qt::RightButton));
    CHECK(gesture.pointed() && *gesture.pointed() == 0);
    CHECK(gesture.move(at + QPointF(0, -60), Qt::RightButton));
    const auto released = gesture.release(Qt::RightButton, Qt::NoButton, at + QPointF(0, -60));
    CHECK(released && *released == 2);
    CHECK(!gesture.armed());
    // The next release is no gesture's.
    CHECK(!gesture.release(Qt::RightButton, Qt::NoButton, at + QPointF(0, -60)));
  }
  // A still click (and one that moved no farther than a click): nothing.
  {
    MouseGestureTracker gesture(4.0, 16.0);
    CHECK(gesture.press(Qt::RightButton, Qt::RightButton, Qt::NoModifier, plain, true, at));
    CHECK(!gesture.release(Qt::RightButton, Qt::NoButton, at + QPointF(2, 1)));
    CHECK(!gesture.armed());
  }
  // A release far from the press without moves between is still a drag.
  {
    MouseGestureTracker gesture(4.0, 16.0);
    CHECK(gesture.press(Qt::RightButton, Qt::RightButton, Qt::NoModifier, plain, true, at));
    const auto released = gesture.release(Qt::RightButton, Qt::NoButton, at + QPointF(-50, 50));
    CHECK(released && *released == 5);
  }
  // Back at the press: no direction.
  {
    MouseGestureTracker gesture(4.0, 16.0);
    CHECK(gesture.press(Qt::RightButton, Qt::RightButton, Qt::NoModifier, plain, true, at));
    CHECK(gesture.move(at + QPointF(60, 0), Qt::RightButton));
    CHECK(gesture.move(at + QPointF(5, 5), Qt::RightButton));
    CHECK(!gesture.release(Qt::RightButton, Qt::NoButton, at + QPointF(5, 5)));
  }
  // Another button pressed: interrupted, the release gives nothing.
  {
    MouseGestureTracker gesture(4.0, 16.0);
    CHECK(gesture.press(Qt::RightButton, Qt::RightButton, Qt::NoModifier, plain, true, at));
    CHECK(gesture.move(at + QPointF(60, 0), Qt::RightButton));
    CHECK(!gesture.press(Qt::LeftButton, Qt::RightButton | Qt::LeftButton, Qt::NoModifier, plain, true, at));
    CHECK(!gesture.armed());
    CHECK(!gesture.release(Qt::RightButton, Qt::LeftButton, at + QPointF(60, 0)));
  }
  // A move without the right button (its release went elsewhere): cut off.
  {
    MouseGestureTracker gesture(4.0, 16.0);
    CHECK(gesture.press(Qt::RightButton, Qt::RightButton, Qt::NoModifier, plain, true, at));
    CHECK(gesture.move(at + QPointF(60, 0), Qt::RightButton));
    CHECK(!gesture.move(at + QPointF(70, 0), Qt::NoButton) && !gesture.armed());
    CHECK(!gesture.release(Qt::RightButton, Qt::NoButton, at + QPointF(70, 0)));
  }
  // Cancelled (Escape): nothing.
  {
    MouseGestureTracker gesture(4.0, 16.0);
    CHECK(gesture.press(Qt::RightButton, Qt::RightButton, Qt::NoModifier, plain, true, at));
    CHECK(gesture.move(at + QPointF(60, 0), Qt::RightButton));
    gesture.cancel();
    CHECK(!gesture.release(Qt::RightButton, Qt::NoButton, at + QPointF(60, 0)));
  }
  // What arms nothing: other keys than the gesture's, no gesture in the
  // scheme, a view that takes none now, another button, the right button
  // with another held, the middle and right chord.
  {
    MouseGestureTracker gesture(4.0, 16.0);
    CHECK(!gesture.press(Qt::RightButton, Qt::RightButton, Qt::NoModifier, ctrl, true, at));
    CHECK(!gesture.press(Qt::RightButton, Qt::RightButton, Qt::ShiftModifier, plain, true, at));
    CHECK(!gesture.press(Qt::RightButton, Qt::RightButton, Qt::ControlModifier | Qt::ShiftModifier, ctrl, true, at));
    CHECK(!gesture.press(Qt::RightButton, Qt::RightButton, Qt::NoModifier, std::nullopt, true, at));
    CHECK(!gesture.press(Qt::RightButton, Qt::RightButton, Qt::NoModifier, plain, false, at));
    CHECK(!gesture.press(Qt::LeftButton, Qt::LeftButton, Qt::NoModifier, plain, true, at));
    CHECK(!gesture.press(Qt::MiddleButton, Qt::MiddleButton, Qt::NoModifier, plain, true, at));
    CHECK(!gesture.press(Qt::RightButton, Qt::RightButton | Qt::MiddleButton, Qt::NoModifier, plain, true, at));
    CHECK(!gesture.armed());
    // Ctrl + right where the scheme takes the plain right drag.
    CHECK(gesture.press(Qt::RightButton, Qt::RightButton, Qt::ControlModifier, ctrl, true, at));
    const auto released = gesture.release(Qt::RightButton, Qt::NoButton, at + QPointF(-40, 0));
    CHECK(released && *released == 4);
  }
}

void settingsRestart() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const QString file = folder.filePath(QStringLiteral("gestures.ini"));
  {
    QSettings store(file, QSettings::IniFormat);
    NavigationSettings fresh;
    loadNavigationDetails(store, fresh);
    CHECK(!fresh.gestures.enabled && !fresh.gestures.anyAssigned()); // off and unassigned at first
    NavigationSettings chosen = withGestures(NavigationScheme::MiddlePan);
    saveNavigationDetails(store, chosen);
    store.sync();
  }
  {
    // The next start reads them back: the two directions, the others none.
    QSettings store(file, QSettings::IniFormat);
    NavigationSettings reopened;
    loadNavigationDetails(store, reopened);
    CHECK(reopened.gestures == withGestures(NavigationScheme::MiddlePan).gestures);
    CHECK(store.value(QStringLiteral("mouseGestures/right")).toString() == QStringLiteral("view.top"));
    CHECK(store.value(QStringLiteral("mouseGestures/up")).toString() == QStringLiteral("view.front"));
    CHECK(store.value(QStringLiteral("mouseGestures/enabled")).toBool());
    CHECK(!store.contains(QStringLiteral("mouseGestures/left")));
    CHECK(!store.contains(QStringLiteral("mouseGestures/down-right")));
    // A direction cleared is no key any more.
    reopened.gestures.commands[2].clear();
    saveNavigationDetails(store, reopened);
    store.sync();
    CHECK(!store.contains(QStringLiteral("mouseGestures/up")));
    CHECK(store.contains(QStringLiteral("mouseGestures/right")));
  }
}

void preferencesTab() {
  const QVector<QPair<NavigationScheme, QString>> schemes{
      {NavigationScheme::MiddlePan, QStringLiteral("Middle pan")},
      {NavigationScheme::RightOrbit, QStringLiteral("Right orbit")},
      {NavigationScheme::Custom, QStringLiteral("Custom")}};
  const QVector<QPair<QString, QString>> commands{{QStringLiteral("view.front"), QStringLiteral("Front")},
                                                  {QStringLiteral("solid.fillet"), QStringLiteral("Fillet")},
                                                  {QStringLiteral("view.top"), QStringLiteral("Top")}};
  NavigationSettings initial;
  NavigationPreferences page(initial, schemes, nullptr, {}, commands);
  int changes = 0;
  page.changed = [&changes] { ++changes; };
  auto* tabs = page.findChild<QTabWidget*>(QStringLiteral("navigationTabs"));
  CHECK(tabs != nullptr && tabs->count() == 3 && tabs->tabText(2) == QStringLiteral("Mouse Gestures"));
  auto* on = page.findChild<QCheckBox*>(QStringLiteral("navigationMouseGestures"));
  auto* keys = page.findChild<QLabel*>(QStringLiteral("navigationMouseGestureKeys"));
  auto* scheme = page.findChild<QComboBox*>(QStringLiteral("navigationScheme"));
  QComboBox* boxes[kMouseGestureDirections] = {};
  bool found = on != nullptr && keys != nullptr && scheme != nullptr;
  for (int direction = 0; direction < kMouseGestureDirections; ++direction) {
    boxes[direction] = page.findChild<QComboBox*>(QStringLiteral("navigationMouseGesture%1").arg(direction));
    found = found && boxes[direction] != nullptr;
  }
  CHECK(found);
  if (!found) return;
  // Off and unassigned at first; the choices wait for the switch.
  CHECK(!on->isChecked() && changes == 0);
  for (QComboBox* box : boxes) {
    CHECK(box->currentData().toString().isEmpty() && !box->isEnabled());
    CHECK(box->count() == commands.size() + 1 && box->findData(QStringLiteral("solid.fillet")) >= 0);
  }
  const QString rightDrag =
      navigationInputText({NavigationInput::RightButton, Qt::NoModifier, false, NavigationAction::None});
  const QString ctrlRightDrag =
      navigationInputText({NavigationInput::RightButton, Qt::ControlModifier, false, NavigationAction::None});
  CHECK(keys->text() == QStringLiteral("Gesture: %1").arg(rightDrag));
  on->setChecked(true);
  CHECK(changes == 1 && page.chosen().gestures.enabled);
  for (QComboBox* box : boxes) CHECK(box->isEnabled());
  // Two directions assigned; the others stay unassigned.
  boxes[0]->setCurrentIndex(boxes[0]->findData(QStringLiteral("view.top")));
  boxes[2]->setCurrentIndex(boxes[2]->findData(QStringLiteral("solid.fillet")));
  CHECK(changes == 3);
  const MouseGestureSettings chosen = page.chosen().gestures;
  CHECK(chosen.enabled && chosen.commands[0] == QStringLiteral("view.top") &&
        chosen.commands[2] == QStringLiteral("solid.fillet"));
  for (int direction : {1, 3, 4, 5, 6, 7}) CHECK(chosen.command(direction).isEmpty());
  // Right Orbit takes the right drag: the gesture is Ctrl + right drag.
  scheme->setCurrentIndex(scheme->findData(int(NavigationScheme::RightOrbit)));
  CHECK(keys->text().startsWith(QStringLiteral("Gesture: %1").arg(ctrlRightDrag)));
  scheme->setCurrentIndex(scheme->findData(int(NavigationScheme::MiddlePan)));
  CHECK(keys->text() == QStringLiteral("Gesture: %1").arg(rightDrag));
  // A direction cleared again.
  boxes[2]->setCurrentIndex(0);
  CHECK(page.chosen().gestures.command(2).isEmpty());
  // A page made again from the chosen settings shows them; a command its
  // list does not offer keeps its binding.
  NavigationSettings saved = page.chosen();
  saved.gestures.commands[4] = QStringLiteral("sketch.line");
  NavigationPreferences reopened(saved, schemes, nullptr, {}, commands);
  auto* reopenedOn = reopened.findChild<QCheckBox*>(QStringLiteral("navigationMouseGestures"));
  auto* reopenedRight = reopened.findChild<QComboBox*>(QStringLiteral("navigationMouseGesture0"));
  auto* reopenedLeft = reopened.findChild<QComboBox*>(QStringLiteral("navigationMouseGesture4"));
  CHECK(reopenedOn && reopenedOn->isChecked());
  CHECK(reopenedRight && reopenedRight->currentData().toString() == QStringLiteral("view.top"));
  CHECK(reopenedLeft && reopenedLeft->currentData().toString() == QStringLiteral("sketch.line"));
}

void guide() {
  QWidget view;
  view.setAttribute(Qt::WA_DontShowOnScreen);
  view.resize(400, 300);
  view.show();
  MouseGestureGuide guide(&view);
  CHECK(!guide.isVisible() && guide.pointerText().isEmpty());
  MouseGestureGuide::Entries entries;
  entries[0] = {QStringLiteral("Top"), true};
  entries[2] = {QStringLiteral("Fillet"), false};
  const QPointF origin(200, 150);
  // Pointing right: the release runs Top, named under the pointer.
  const QPointF right(260, 152);
  guide.showAt(origin, right, entries, 0, 16.0);
  CHECK(guide.isVisible() && guide.geometry() == view.rect());
  CHECK(guide.pointerText() == QStringLiteral("Top"));
  const QRectF label = guide.pointerLabelRect();
  CHECK(!label.isEmpty() && label.top() > right.y() && label.left() <= right.x() && label.right() >= right.x());
  CHECK(guide.accessibleDescription() == QStringLiteral("Top"));
  // Each assigned direction's label lies on its side of the press.
  CHECK(guide.entryRect(0).left() > origin.x() && guide.entryRect(2).bottom() < origin.y());
  CHECK(guide.entryRect(4).width() < 10.0); // unassigned: a dot
  // Pointing up at a command not available now: said in words.
  guide.showAt(origin, QPointF(200, 80), entries, 2, 16.0);
  CHECK(guide.pointerText().contains(QStringLiteral("Fillet")) &&
        guide.pointerText().contains(QStringLiteral("not available")));
  // Pointing at an unassigned direction, or nowhere yet: nothing named.
  guide.showAt(origin, QPointF(130, 150), entries, 4, 16.0);
  CHECK(guide.pointerText().isEmpty() && guide.pointerLabelRect().isEmpty());
  guide.showAt(origin, QPointF(205, 150), entries, std::nullopt, 16.0);
  CHECK(guide.pointerText().isEmpty());
  // Near the bottom edge the label goes above the pointer.
  guide.showAt(QPointF(200, 270), QPointF(260, 295), entries, 0, 16.0);
  CHECK(guide.pointerLabelRect().bottom() < 295.0);
  guide.dismiss();
  CHECK(!guide.isVisible());
}

} // namespace

int mouseGestureTests() {
  failures = 0;
  directions();
  keysBySchemes();
  tracker();
  settingsRestart();
  preferencesTab();
  guide();
  return failures;
}
MITCAD_UNIT_TEST(mouseGestureTests);
