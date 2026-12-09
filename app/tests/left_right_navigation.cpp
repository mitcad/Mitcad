// SPDX-License-Identifier: MIT
// The left and the right button held together and dragged (mitcad#3864,
// view/LeftRightChord.hpp and the navigation row
// NavigationInput::LeftRightButtons): either press order starts the drag
// while the first button has not begun its own, either release ends it, the
// button still held and any other pressed meanwhile go up without a click,
// and a cut-off or lost release leaves the next click and drag as before.
// The row: unassigned in every scheme and preset, without keys only, saved
// by its own number and loaded as None from a table saved before it;
// Preferences show it as Left + right drag before the three-finger row,
// and the guide names it with its action.
#include "UnitTests.hpp"
#include <cstdio>

#include <QComboBox>
#include <QPointF>
#include <QSettings>
#include <QTableWidget>
#include <QTemporaryDir>
#include <Qt>

#include "view/LeftRightChord.hpp"
#include "view/NavigationPreferences.hpp"

namespace {
using mitcad::LeftRightChord;
using Step = LeftRightChord::Step;

int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "left_right_navigation.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

const QPointF kAt(100, 80);
const Qt::MouseButtons kBoth = Qt::LeftButton | Qt::RightButton;

void pressOrderTests() {
  // The left button first, then the right one: the drag; the right one up
  // first ends it, the left one still held is the gesture's until it is up.
  LeftRightChord chord(4.0);
  CHECK(!chord.starts(Qt::LeftButton, Qt::LeftButton, true));
  CHECK(!chord.press(Qt::LeftButton, Qt::LeftButton, kAt));
  CHECK(chord.move(kAt + QPointF(2, 2), Qt::LeftButton) == Step::Pass); // a tremble within a click
  CHECK(chord.starts(Qt::RightButton, kBoth, true));
  chord.begin();
  CHECK(chord.active() && chord.engaged());
  CHECK(chord.move(kAt + QPointF(30, 0), kBoth) == Step::Drag);
  CHECK(chord.move(kAt + QPointF(60, 10), kBoth) == Step::Drag);
  CHECK(chord.release(Qt::RightButton, Qt::LeftButton) == Step::End);
  CHECK(!chord.active() && chord.engaged());
  CHECK(chord.move(kAt + QPointF(90, 10), Qt::LeftButton) == Step::Held); // no window selection
  CHECK(chord.release(Qt::LeftButton, Qt::NoButton) == Step::Held);       // no click
  CHECK(!chord.engaged());
  // The next left click is a click again.
  CHECK(!chord.press(Qt::LeftButton, Qt::LeftButton, kAt));
  CHECK(chord.release(Qt::LeftButton, Qt::NoButton) == Step::Pass);

  // The right button first, then the left one, the left one up first: the
  // right one's release opens no menu.
  CHECK(!chord.press(Qt::RightButton, Qt::RightButton, kAt));
  CHECK(chord.starts(Qt::LeftButton, kBoth, true));
  chord.begin();
  CHECK(chord.move(kAt + QPointF(0, 40), kBoth) == Step::Drag);
  CHECK(chord.release(Qt::LeftButton, Qt::RightButton) == Step::End);
  CHECK(chord.release(Qt::RightButton, Qt::NoButton) == Step::Held);
  CHECK(!chord.engaged());
  // A plain right click afterwards is no part of it: the menu opens.
  CHECK(!chord.press(Qt::RightButton, Qt::RightButton, kAt));
  CHECK(chord.release(Qt::RightButton, Qt::NoButton) == Step::Pass);

  // Both released at once (the second release sees nothing held).
  CHECK(!chord.press(Qt::LeftButton, Qt::LeftButton, kAt));
  CHECK(chord.starts(Qt::RightButton, kBoth, true));
  chord.begin();
  CHECK(chord.release(Qt::LeftButton, Qt::NoButton) == Step::End);
  CHECK(!chord.engaged());
}

void soloDragTests() {
  // The first button's own drag began (beyond the click's distance): the
  // second button is no gesture; the drag stays what it was.
  LeftRightChord chord(4.0);
  chord.press(Qt::LeftButton, Qt::LeftButton, kAt);
  CHECK(chord.move(kAt + QPointF(10, 0), Qt::LeftButton) == Step::Pass);
  CHECK(!chord.starts(Qt::RightButton, kBoth, true));
  CHECK(!chord.press(Qt::RightButton, kBoth, kAt + QPointF(10, 0)));
  CHECK(chord.move(kAt + QPointF(20, 0), kBoth) == Step::Pass);
  CHECK(chord.release(Qt::RightButton, Qt::LeftButton) == Step::Pass);
  CHECK(chord.release(Qt::LeftButton, Qt::NoButton) == Step::Pass);
  // A right drag that began, then the left button: the right drag's.
  chord.press(Qt::RightButton, Qt::RightButton, kAt);
  chord.move(kAt + QPointF(0, 12), Qt::RightButton);
  CHECK(!chord.starts(Qt::LeftButton, kBoth, true));
  // Not allowed by the view (a key held, the orientation cube, a sketch
  // tool's left button): no gesture either.
  LeftRightChord other(4.0);
  other.press(Qt::LeftButton, Qt::LeftButton, kAt);
  CHECK(!other.starts(Qt::RightButton, kBoth, false));
  // The middle button held too: not the left and the right one alone.
  LeftRightChord middle(4.0);
  middle.press(Qt::LeftButton, Qt::LeftButton, kAt);
  CHECK(!middle.starts(Qt::RightButton, kBoth | Qt::MiddleButton, true));
  // The middle button first, then the left and the right: no first button
  // of the gesture.
  LeftRightChord third(4.0);
  third.press(Qt::MiddleButton, Qt::MiddleButton, kAt);
  third.press(Qt::LeftButton, Qt::MiddleButton | Qt::LeftButton, kAt);
  CHECK(!third.starts(Qt::RightButton, kBoth, true));
  // The first button went up where the view did not see it: a later press
  // of the other one alone starts nothing.
  LeftRightChord lost(4.0);
  lost.press(Qt::LeftButton, Qt::LeftButton, kAt);
  lost.move(kAt, Qt::NoButton);
  CHECK(!lost.starts(Qt::RightButton, kBoth, true));
}

void otherButtonTests() {
  // The middle button pressed during the drag is the gesture's, as is its
  // release; the drag goes on.
  LeftRightChord chord(4.0);
  chord.press(Qt::LeftButton, Qt::LeftButton, kAt);
  chord.begin();
  CHECK(chord.press(Qt::MiddleButton, kBoth | Qt::MiddleButton, kAt));
  CHECK(chord.move(kAt + QPointF(5, 5), kBoth | Qt::MiddleButton) == Step::Drag);
  CHECK(chord.release(Qt::MiddleButton, kBoth) == Step::Held);
  CHECK(chord.active());
  CHECK(chord.release(Qt::RightButton, Qt::LeftButton) == Step::End);
  // Pressing the right one again while the left is held: still the
  // gesture's, no new drag and no menu.
  CHECK(chord.press(Qt::RightButton, kBoth, kAt));
  CHECK(!chord.starts(Qt::RightButton, kBoth, true));
  CHECK(chord.release(Qt::RightButton, Qt::LeftButton) == Step::Held);
  CHECK(chord.release(Qt::LeftButton, Qt::NoButton) == Step::Held);
  CHECK(!chord.engaged());
}

void cancelTests() {
  // A move that shows a button up (its release went elsewhere) ends the
  // drag; the one still held stays the gesture's.
  LeftRightChord chord(4.0);
  chord.press(Qt::RightButton, Qt::RightButton, kAt);
  chord.begin();
  CHECK(chord.move(kAt + QPointF(20, 0), Qt::LeftButton) == Step::End);
  CHECK(chord.engaged() && !chord.active());
  CHECK(chord.release(Qt::LeftButton, Qt::NoButton) == Step::Held);
  CHECK(!chord.engaged());
  // Both releases lost: a move without buttons ends it all, and the next
  // move is the view's.
  chord.press(Qt::LeftButton, Qt::LeftButton, kAt);
  chord.begin();
  CHECK(chord.move(kAt, Qt::NoButton) == Step::End);
  CHECK(!chord.engaged());
  CHECK(chord.move(kAt + QPointF(1, 0), Qt::NoButton) == Step::Pass);
  // The view's input cut off (the window deactivated, a dialog): the drag
  // ends, the buttons still held stay the gesture's until they are up.
  chord.press(Qt::LeftButton, Qt::LeftButton, kAt);
  chord.begin();
  chord.cancel();
  CHECK(!chord.active() && chord.engaged());
  CHECK(chord.release(Qt::RightButton, Qt::LeftButton) == Step::Held);
  CHECK(chord.release(Qt::LeftButton, Qt::NoButton) == Step::Held);
  CHECK(!chord.engaged());
  // Cut off and both releases lost: the next press alone is a press of the
  // view's again, and may begin a new gesture.
  chord.press(Qt::LeftButton, Qt::LeftButton, kAt);
  chord.begin();
  chord.cancel();
  CHECK(!chord.press(Qt::LeftButton, Qt::LeftButton, kAt));
  CHECK(!chord.engaged());
  CHECK(chord.starts(Qt::RightButton, kBoth, true));
  // Cut off without a gesture: nothing left over.
  LeftRightChord idle(4.0);
  idle.press(Qt::LeftButton, Qt::LeftButton, kAt);
  idle.cancel();
  CHECK(!idle.engaged() && !idle.starts(Qt::RightButton, kBoth, true));
  // The row unbound: everything forgotten.
  chord.begin();
  chord.reset();
  CHECK(!chord.engaged());
}

void tableTests() {
  using namespace mitcad;
  using Input = NavigationInput;
  using Action = NavigationAction;
  // Its number comes after every earlier input's: saved tables keep theirs.
  CHECK(int(Input::ThreeFingerScroll) == 7 && int(Input::LeftRightButtons) == 8);
  // One row without keys in every scheme, unassigned: the schemes and the
  // presets stay as they were; listed just before the three-finger row.
  for (int scheme = 0; scheme <= int(NavigationScheme::MiddlePanCtrlShiftZoom); ++scheme) {
    const auto rows = navigationBindings(NavigationScheme(scheme));
    int found = 0;
    for (qsizetype row = 0; row < rows.size(); ++row) {
      if (rows[row].input == Input::LeftRightButtons) {
        ++found;
        CHECK(rows[row].modifiers == Qt::NoModifier && !rows[row].f4 && rows[row].action == Action::None);
        CHECK(row + 2 == rows.size() && rows[row + 1].input == Input::ThreeFingerScroll);
      }
    }
    CHECK(found == 1);
    NavigationSettings each;
    each.scheme = NavigationScheme(scheme);
    if (each.scheme == NavigationScheme::Custom) {
      each.customBindings = navigationBindings(NavigationScheme::Custom);
    }
    CHECK(navigationAction(each, Input::LeftRightButtons, Qt::NoModifier) == Action::None);
  }
  for (const NavigationPresetSpec& spec : kNavigationPresets) {
    NavigationSettings preset;
    preset.scheme = spec.scheme;
    preset.preset = spec.preset;
    CHECK(navigationAction(preset, Input::LeftRightButtons, Qt::NoModifier) == Action::None);
  }
  // Without keys only, a chord of two buttons as the middle and right ones.
  CHECK(navigationInputIsChord(Input::LeftRightButtons));
  for (const Action action : {Action::Orbit, Action::Pan, Action::Zoom}) {
    CHECK(navigationBindingAllowed({Input::LeftRightButtons, Qt::NoModifier, false, action}));
  }
  CHECK(!navigationBindingAllowed({Input::LeftRightButtons, Qt::ShiftModifier, false, Action::Orbit}));
  CHECK(!navigationBindingAllowed({Input::LeftRightButtons, Qt::AltModifier, false, Action::Orbit}));
  CHECK(!navigationBindingAllowed({Input::LeftRightButtons, Qt::NoModifier, true, Action::Orbit}));
  CHECK(!navigationBindingAllowed({NavigationInput(9), Qt::NoModifier, false, Action::Orbit}));
  // A Custom table from Middle pan with the row set to Orbit: the plain left
  // drag stays the selection's, the right drag and the other rows as they
  // were; the mouse gestures keep the plain right drag.
  NavigationSettings custom;
  custom.scheme = NavigationScheme::Custom;
  custom.customBindings = navigationBindings(NavigationScheme::MiddlePan);
  for (auto& row : custom.customBindings) {
    if (row.input == Input::LeftRightButtons) {
      row.action = Action::Orbit;
    }
  }
  CHECK(navigationAction(custom, Input::LeftRightButtons, Qt::NoModifier) == Action::Orbit);
  CHECK(navigationAction(custom, Input::LeftRightButtons, Qt::ShiftModifier) == Action::None);
  CHECK(navigationAction(custom, Input::LeftButton, Qt::NoModifier) == Action::None);
  CHECK(navigationAction(custom, Input::RightButton, Qt::NoModifier) == Action::None);
  CHECK(navigationAction(custom, Input::MiddleButton, Qt::NoModifier) == Action::Pan);
  CHECK(navigationAction(custom, Input::MiddleRightButtons, Qt::NoModifier) == Action::None);
  custom.gestures.enabled = true;
  custom.gestures.commands[0] = QStringLiteral("view.top");
  CHECK(mouseGestureKeys(custom) == Qt::KeyboardModifiers(Qt::NoModifier));

  // Saved and loaded by its own number; a table saved before the row
  // existed loads with it unassigned and keeps its other rows.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString path = directory.filePath(QStringLiteral("left-right.ini"));
  {
    QSettings store(path, QSettings::IniFormat);
    saveNavigationDetails(store, custom);
    store.sync();
    CHECK(store.value(QStringLiteral("view/navigationBindings"))
              .toByteArray()
              .contains(QByteArrayLiteral("{\"action\":1,\"f4\":false,\"input\":8,\"modifiers\":0}")));
  }
  {
    QSettings store(path, QSettings::IniFormat);
    NavigationSettings reopened;
    reopened.scheme = NavigationScheme::Custom;
    loadNavigationDetails(store, reopened);
    CHECK(navigationAction(reopened, Input::LeftRightButtons, Qt::NoModifier) == Action::Orbit);
    CHECK(navigationAction(reopened, Input::MiddleButton, Qt::NoModifier) == Action::Pan);
    for (const Action action : {Action::Pan, Action::Zoom}) {
      NavigationSettings changed = reopened;
      for (auto& row : changed.customBindings) {
        if (row.input == Input::LeftRightButtons) {
          row.action = action;
        }
      }
      saveNavigationDetails(store, changed);
      NavigationSettings again;
      again.scheme = NavigationScheme::Custom;
      loadNavigationDetails(store, again);
      CHECK(navigationAction(again, Input::LeftRightButtons, Qt::NoModifier) == action);
    }
    store.setValue(QStringLiteral("view/navigationBindings"),
                   QByteArrayLiteral("[{\"input\":1,\"modifiers\":0,\"f4\":false,\"action\":3},"
                                     "{\"input\":2,\"modifiers\":0,\"f4\":false,\"action\":1},"
                                     "{\"input\":7,\"modifiers\":0,\"f4\":false,\"action\":1}]"));
    NavigationSettings older;
    older.scheme = NavigationScheme::Custom;
    loadNavigationDetails(store, older);
    CHECK(navigationAction(older, Input::MiddleButton, Qt::NoModifier) == Action::Zoom);
    CHECK(navigationAction(older, Input::RightButton, Qt::NoModifier) == Action::Orbit);
    CHECK(navigationAction(older, Input::ThreeFingerScroll, Qt::NoModifier) == Action::Orbit);
    CHECK(navigationAction(older, Input::LeftRightButtons, Qt::NoModifier) == Action::None);
    // A hand-edited row with keys is dropped.
    store.setValue(QStringLiteral("view/navigationBindings"),
                   QByteArrayLiteral("[{\"input\":8,\"modifiers\":33554432,\"f4\":false,\"action\":1}]"));
    loadNavigationDetails(store, older);
    CHECK(navigationAction(older, Input::LeftRightButtons, Qt::NoModifier) == Action::None);
    CHECK(navigationAction(older, Input::LeftRightButtons, Qt::ShiftModifier) == Action::None);
  }
}

void preferencesTests() {
  using namespace mitcad;
  const QVector<QPair<NavigationScheme, QString>> schemes{
      {NavigationScheme::MiddlePan, QStringLiteral("Middle pan")},
      {NavigationScheme::AltButtons, QStringLiteral("Alt buttons")},
      {NavigationScheme::MiddlePanF4, QStringLiteral("F4")},
      {NavigationScheme::MiddleOrbit, QStringLiteral("Middle orbit")},
      {NavigationScheme::RightOrbit, QStringLiteral("Right orbit")},
      {NavigationScheme::Trackpad, QStringLiteral("Trackpad")},
      {NavigationScheme::TrackpadShift, QStringLiteral("Trackpad Shift")},
      {NavigationScheme::Custom, QStringLiteral("Custom")}};
  NavigationSettings initial;
  initial.scheme = NavigationScheme::MiddlePan;
  NavigationPreferences form(initial, schemes);
  auto* table = form.findChild<QTableWidget*>(QStringLiteral("navigationBindings"));
  auto* guide = form.findChild<QWidget*>(QStringLiteral("navigationVisualGuide"));
  CHECK(table != nullptr && guide != nullptr);
  if (table == nullptr || guide == nullptr) {
    return;
  }
  const QSize guideSize = guide->sizeHint();
  const auto rows = navigationBindings(NavigationScheme::MiddlePan);
  CHECK(table->rowCount() == rows.size());
  int leftRight = -1;
  for (int row = 0; row < rows.size(); ++row) {
    if (rows[row].input == NavigationInput::LeftRightButtons) {
      leftRight = row;
    }
  }
  CHECK(leftRight >= 0);
  if (leftRight < 0) {
    return;
  }
  // Its label as the Middle + right drag row's, offered, None, with every
  // action to choose.
  CHECK(table->item(leftRight, 0) && table->item(leftRight, 0)->text() == QStringLiteral("Left + right drag"));
  CHECK(!table->isRowHidden(leftRight));
  auto* editor = qobject_cast<QComboBox*>(table->cellWidget(leftRight, 1));
  CHECK(editor && editor->isEnabled() && editor->currentData().toInt() == int(NavigationAction::None));
  CHECK(editor && editor->count() == 4 && !editor->toolTip().isEmpty());
  CHECK(!guide->accessibleDescription().contains(QStringLiteral("Left + right drag")));
  if (editor == nullptr) {
    return;
  }
  // Set to Orbit: Custom, from the scheme shown, the other rows kept; the
  // guide names it with its action, at the same size.
  editor->setCurrentIndex(editor->findData(int(NavigationAction::Orbit)));
  const NavigationSettings chosen = form.chosen();
  CHECK(chosen.scheme == NavigationScheme::Custom);
  CHECK(navigationAction(chosen, NavigationInput::LeftRightButtons, Qt::NoModifier) == NavigationAction::Orbit);
  CHECK(navigationAction(chosen, NavigationInput::MiddleButton, Qt::NoModifier) == NavigationAction::Pan);
  CHECK(navigationAction(chosen, NavigationInput::MiddleButton, Qt::ShiftModifier) == NavigationAction::Orbit);
  CHECK(guide->accessibleDescription().contains(QStringLiteral("Left + right drag: Orbit")));
  CHECK(guide->sizeHint() == guideSize);
  // A page opened with that table shows the row as saved.
  NavigationPreferences reopened(chosen, schemes);
  auto* reopenedTable = reopened.findChild<QTableWidget*>(QStringLiteral("navigationBindings"));
  auto* reopenedEditor =
      reopenedTable ? qobject_cast<QComboBox*>(reopenedTable->cellWidget(leftRight, 1)) : nullptr;
  CHECK(reopenedEditor && reopenedEditor->currentData().toInt() == int(NavigationAction::Orbit));
  // The label in every summary.
  CHECK(navigationInputText({NavigationInput::LeftRightButtons, Qt::NoModifier, false, NavigationAction::Orbit}) ==
        QStringLiteral("Left + right drag"));
}

} // namespace

int leftRightNavigationTests() {
  failures = 0;
  pressOrderTests();
  soloDragTests();
  otherButtonTests();
  cancelTests();
  tableTests();
  preferencesTests();
  return failures;
}
MITCAD_UNIT_TEST(leftRightNavigationTests);
