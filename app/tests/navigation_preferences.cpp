// SPDX-License-Identifier: MIT
#include "UnitTests.hpp"
#include <algorithm>
#include <cstdio>
#include <memory>

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QEventLoop>
#include <QFormLayout>
#include <QGroupBox>
#include <QKeyEvent>
#include <QLabel>
#include <QMargins>
#include <QPoint>
#include <QPushButton>
#include <QRect>
#include <QSlider>
#include <QSpinBox>
#include <QTabWidget>
#include <QTableWidget>
#include <QTemporaryDir>
#include <QVBoxLayout>

#include "view/NavigationPreferences.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "navigation_preferences.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)
}

int navigationPreferencesTests() {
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
  int changes = 0;
  form.changed = [&changes] { ++changes; };
  auto* scheme = form.findChild<QComboBox*>(QStringLiteral("navigationScheme"));
  auto* seed = form.findChild<QComboBox*>(QStringLiteral("navigationStartFrom"));
  auto* seedButton = form.findChild<QPushButton*>(QStringLiteral("navigationSeed"));
  auto* table = form.findChild<QTableWidget*>(QStringLiteral("navigationBindings"));
  auto* guide = form.findChild<QWidget*>(QStringLiteral("navigationVisualGuide"));
  CHECK(scheme && seed && seedButton && table && guide);
  if (!scheme || !seed || !seedButton || !table || !guide) return failures;
  CHECK(changes == 0);
  CHECK(guide->accessibleDescription().contains(QStringLiteral("Middle drag: Pan")));
  CHECK(table->rowCount() == navigationBindings(NavigationScheme::MiddlePan).size());

  // Editing a preset preserves its other gestures and enters Custom.
  int middle = -1;
  const auto bindings = navigationBindings(NavigationScheme::MiddlePan);
  for (int row = 0; row < bindings.size(); ++row) {
    const auto& binding = bindings[row];
    auto* editor = qobject_cast<QComboBox*>(table->cellWidget(row, 1));
    CHECK(editor != nullptr);
    if (!navigationBindingAllowed(binding)) CHECK(editor && !editor->isEnabled());
    if (binding.input == NavigationInput::MiddleButton && binding.modifiers == Qt::NoModifier) middle = row;
  }
  CHECK(middle >= 0);
  // Three fingers slid (mitcad#3398): the table's last row, unassigned, and
  // hidden where the slide does not reach the view (mitcad#3624; the tests'
  // offscreen platform among them).
  {
    int three = -1;
    for (int row = 0; row < bindings.size(); ++row) {
      if (bindings[row].input == NavigationInput::ThreeFingerScroll) three = row;
    }
    CHECK(three == bindings.size() - 1);
    if (three >= 0) {
      CHECK(table->item(three, 0) && table->item(three, 0)->text() == QStringLiteral("Three-finger scroll"));
      CHECK(table->isRowHidden(three) == (currentThreeFingerScrollOffer() == ThreeFingerOffer::Hidden));
      auto* editor = qobject_cast<QComboBox*>(table->cellWidget(three, 1));
      CHECK(editor && editor->isEnabled() &&
            editor->currentData().toInt() == int(NavigationAction::None));
    }
  }
  // A short binding table initially reveals a useful gesture, rather than
  // spending its whole viewport on disabled reserved left-button rows. The
  // page at its natural height: the table at about its minimum.
  form.setAttribute(Qt::WA_DontShowOnScreen);
  form.resize(900, form.sizeHint().height());
  form.show();
  QCoreApplication::processEvents(QEventLoop::ExcludeUserInputEvents);
  CHECK(table->height() >= NavigationBindingsTable::kMinimumHeight);
  if (middle >= 0) {
    CHECK(table->rowAt(1) == middle);
    CHECK(table->viewport()->rect().contains(table->visualItemRect(table->item(middle, 0))));
  }
  if (middle >= 0) {
    auto* editor = qobject_cast<QComboBox*>(table->cellWidget(middle, 1));
    if (editor) editor->setCurrentIndex(editor->findData(int(NavigationAction::Zoom)));
    CHECK(form.chosen().scheme == NavigationScheme::Custom);
    CHECK(navigationAction(form.chosen(), NavigationInput::MiddleButton, Qt::NoModifier) == NavigationAction::Zoom);
    CHECK(navigationAction(form.chosen(), NavigationInput::MiddleButton, Qt::ShiftModifier) == NavigationAction::Orbit);
    CHECK(guide->accessibleDescription().contains(QStringLiteral("Middle drag: Zoom")));
  }

  // Start from explicitly replaces the custom table, including trackpad rows.
  seed->setCurrentIndex(seed->findData(int(NavigationScheme::TrackpadShift)));
  seedButton->click();
  CHECK(form.chosen().scheme == NavigationScheme::Custom);
  CHECK(navigationAction(form.chosen(), NavigationInput::TrackpadScroll, Qt::NoModifier) == NavigationAction::Pan);
  CHECK(navigationAction(form.chosen(), NavigationInput::TrackpadScroll, Qt::ShiftModifier) == NavigationAction::Orbit);
  CHECK(guide->accessibleDescription().contains(QStringLiteral("Two-finger scroll: Pan")));
  // Rebuilding for another preset and revealing a hidden pane both use its
  // first active editable row, without changing the canonical row ids.
  scheme->setCurrentIndex(scheme->findData(int(NavigationScheme::RightOrbit)));
  int right = -1;
  const auto rightBindings = navigationBindings(NavigationScheme::RightOrbit);
  for (int row = 0; row < rightBindings.size(); ++row) {
    if (navigationBindingAllowed(rightBindings[row]) && rightBindings[row].action != NavigationAction::None) {
      right = row;
      break;
    }
  }
  QCoreApplication::processEvents(QEventLoop::ExcludeUserInputEvents);
  CHECK(right >= 0 && table->rowAt(1) == right);
  table->scrollToBottom();
  form.hide();
  form.show();
  QCoreApplication::processEvents(QEventLoop::ExcludeUserInputEvents);
  CHECK(right >= 0 && table->rowAt(1) == right);
  // A taller page gives its spare height to the table (mitcad#1394): the
  // rest keeps its height, and the page's last line ends at its bottom.
  {
    const int natural = table->height();
    form.resize(900, form.height() + 200);
    QCoreApplication::processEvents(QEventLoop::ExcludeUserInputEvents);
    CHECK(table->height() >= natural + 190);
    auto* hint = form.findChild<QLabel*>(QStringLiteral("navigationGuideExplanation"));
    CHECK(hint != nullptr);
    if (hint) CHECK(form.height() - hint->mapTo(&form, QPoint(0, hint->height())).y() <= 12);
    form.resize(900, form.sizeHint().height());
    QCoreApplication::processEvents(QEventLoop::ExcludeUserInputEvents);
  }
  form.hide();
  seed->setCurrentIndex(seed->findData(int(NavigationScheme::TrackpadShift)));
  seedButton->click();

  for (const char* name : {"navigationOrbitSpeed", "navigationPanSpeed", "navigationZoomSpeed", "navigationTrackpadSpeed"}) {
    auto* slider = form.findChild<QSlider*>(QString::fromLatin1(name));
    auto* reset = form.findChild<QPushButton*>(QString::fromLatin1(name) + QStringLiteral("Reset"));
    CHECK(slider && reset);
    if (!slider || !reset) continue;
    CHECK(slider->value() == 100);
    const int before = changes;
    slider->setValue(235);
    CHECK(changes > before);
    reset->click();
    CHECK(slider->value() == 100);
  }
  auto* zoom = form.findChild<QSlider*>(QStringLiteral("navigationZoomSpeed"));
  // The orbit style (mitcad#5956, GitHub mitcad/Mitcad#1845) in place of
  // Constrained orbit: Free first and chosen, then Turntable (Z stays up),
  // Trackball Classic, Trackball and Rounded Arcball, each with a tooltip.
  auto* orbitStyle = form.findChild<QComboBox*>(QStringLiteral("navigationOrbitStyle"));
  CHECK(zoom && orbitStyle && !form.findChild<QCheckBox*>(QStringLiteral("navigationConstrainedOrbit")));
  if (orbitStyle) {
    CHECK(orbitStyle->count() == 5 && orbitStyle->currentData().toInt() == int(OrbitStyle::Free));
    const QStringList texts{QStringLiteral("Free"), QStringLiteral("Turntable (Z stays up)"),
                            QStringLiteral("Trackball Classic"), QStringLiteral("Trackball"),
                            QStringLiteral("Rounded Arcball")};
    for (int i = 0; i < orbitStyle->count() && i < texts.size(); ++i) {
      CHECK(orbitStyle->itemText(i) == texts[i]);
      CHECK(orbitStyle->itemData(i).toInt() == int(kOrbitStyles[i]));
      CHECK(!orbitStyle->itemData(i, Qt::ToolTipRole).toString().isEmpty());
    }
    CHECK(!orbitStyle->toolTip().isEmpty());
    // The page's guide names the style it shows.
    for (const OrbitStyle style : kOrbitStyles) {
      orbitStyle->setCurrentIndex(orbitStyle->findData(int(style)));
      CHECK(form.chosen().orbitStyle == style);
      CHECK(form.chosen().constrainedOrbit() == (style == OrbitStyle::Turntable));
      auto* shown = dynamic_cast<NavigationGuide*>(guide);
      CHECK(shown != nullptr && shown->navigation().orbitStyle == style);
    }
    CHECK(navigationGuideOrbitText(OrbitStyle::TrackballClassic).contains(QStringLiteral("Trackball Classic")));
  }
  if (zoom) zoom->setValue(150);
  if (orbitStyle) orbitStyle->setCurrentIndex(orbitStyle->findData(int(OrbitStyle::Turntable)));
  CHECK(form.chosen().zoomSpeed == 1.5);
  CHECK(form.chosen().constrainedOrbit());
  // The arrow keys' step (mitcad#1211): 15 degrees by default, 1 to 90.
  auto* turnStep = form.findChild<QSpinBox*>(QStringLiteral("navigationTurnStep"));
  CHECK(turnStep && turnStep->value() == 15 && turnStep->minimum() == 1 && turnStep->maximum() == 90);
  if (turnStep) turnStep->setValue(30);
  CHECK(form.chosen().turnStep == 30.0);
  // View › Turntable's speed (mitcad#3249): 30 degrees a second by
  // default, 1 to 360.
  auto* turntable = form.findChild<QSpinBox*>(QStringLiteral("navigationTurntableSpeed"));
  CHECK(turntable && turntable->value() == 30 && turntable->minimum() == 1 && turntable->maximum() == 360);
  if (turntable) turntable->setValue(90);
  CHECK(form.chosen().turntableSpeed == 90.0);
  // The orbit's center (mitcad#1791): Model by default, then Cursor.
  auto* orbitCenter = form.findChild<QComboBox*>(QStringLiteral("navigationOrbitCenter"));
  CHECK(orbitCenter && orbitCenter->count() == 2 && orbitCenter->currentData().toInt() == int(OrbitCenter::Model));
  if (orbitCenter) {
    CHECK(orbitCenter->itemText(0) == QStringLiteral("Model") && orbitCenter->itemText(1) == QStringLiteral("Cursor"));
    orbitCenter->setCurrentIndex(orbitCenter->findData(int(OrbitCenter::Cursor)));
  }
  CHECK(form.chosen().orbitCenter == OrbitCenter::Cursor);
  // The two-finger scroll's directions (mitcad#1873): off by default,
  // each check box its own setting.
  auto* reverseX = form.findChild<QCheckBox*>(QStringLiteral("navigationReversePanHorizontal"));
  auto* reverseY = form.findChild<QCheckBox*>(QStringLiteral("navigationReversePanVertical"));
  auto* reverseOrbit = form.findChild<QCheckBox*>(QStringLiteral("navigationReverseScrollOrbit"));
  CHECK(reverseX && reverseY && reverseOrbit);
  if (reverseX && reverseY && reverseOrbit) {
    CHECK(!reverseX->isChecked() && !reverseY->isChecked() && !reverseOrbit->isChecked());
    CHECK(reverseX->text() == QStringLiteral("Reverse horizontal pan") &&
          reverseY->text() == QStringLiteral("Reverse vertical pan") &&
          reverseOrbit->text() == QStringLiteral("Reverse scroll orbit"));
    const int before = changes;
    reverseY->setChecked(true);
    CHECK(changes > before);
    reverseOrbit->setChecked(true);
  }
  CHECK(!form.chosen().reversePanHorizontal && form.chosen().reversePanVertical && form.chosen().reverseScrollOrbit);

  // Cube turns and turning onto a face fit by default; Keep zoom on cube
  // turns and face views keeps the zoom (mitcad#2684; named for the cube's
  // edges and corners too since mitcad#3096).
  auto* keepZoom = form.findChild<QCheckBox*>(QStringLiteral("navigationKeepZoomOnFaces"));
  CHECK(keepZoom);
  if (keepZoom) {
    CHECK(!keepZoom->isChecked() && keepZoom->text() == QStringLiteral("Keep zoom on cube turns and face views"));
    CHECK(keepZoom->toolTip().contains(QStringLiteral("edges and corners")));
    const int before = changes;
    keepZoom->setChecked(true);
    CHECK(changes > before);
  }
  CHECK(form.chosen().keepZoomOnFaces);

  // Middle click accepts (mitcad#4136): off by default, beside the mouse
  // mapping, its tooltip one short line.
  auto* middleAccepts = form.findChild<QCheckBox*>(QStringLiteral("navigationMiddleClickAccepts"));
  CHECK(middleAccepts);
  if (middleAccepts) {
    CHECK(!middleAccepts->isChecked() && middleAccepts->text() == QStringLiteral("Middle click accepts"));
    CHECK(middleAccepts->toolTip().contains(QStringLiteral("sketch tool")) && middleAccepts->toolTip().size() <= 100);
    CHECK(!form.chosen().middleClickAccepts);
    const int before = changes;
    middleAccepts->setChecked(true);
    CHECK(changes > before);
  }
  CHECK(form.chosen().middleClickAccepts);

  // Roll near the edge (mitcad#5006): off by default, beside the orbit
  // center; its tooltip names the band and the orbit style it does not
  // work with, Turntable (mitcad#5956).
  auto* edgeRoll = form.findChild<QCheckBox*>(QStringLiteral("navigationOrbitEdgeRoll"));
  CHECK(edgeRoll);
  if (edgeRoll) {
    CHECK(!edgeRoll->isChecked() && edgeRoll->text() == QStringLiteral("Roll near the edge"));
    CHECK(edgeRoll->toolTip().contains(QStringLiteral("outer fifth")) &&
          edgeRoll->toolTip().contains(QStringLiteral("Turntable style")) && edgeRoll->toolTip().size() <= 100);
    CHECK(!form.chosen().orbitEdgeRoll);
    const int before = changes;
    edgeRoll->setChecked(true);
    CHECK(changes > before);
  }
  CHECK(form.chosen().orbitEdgeRoll);

  // The 3D mouse's tab (mitcad#951): its speed, a reversed axis, an axis
  // off, a lock and a button's command go into the settings.
  auto* spaceSpeed = form.findChild<QSlider*>(QStringLiteral("navigationSpaceMouseSpeed"));
  auto* reverseTx = form.findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseReverse0"));
  auto* rollOn = form.findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseAxis5"));
  auto* lockRotation = form.findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseLockRotation"));
  auto* firstButton = form.findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseButton0"));
  auto* secondButton = form.findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseButton1"));
  CHECK(spaceSpeed && reverseTx && rollOn && lockRotation && firstButton && secondButton);
  if (firstButton && secondButton) {
    CHECK(firstButton->currentData().toString() == QStringLiteral("view.fit"));
    CHECK(secondButton->currentData().toString() == QStringLiteral("view.home"));
    firstButton->setCurrentIndex(firstButton->findData(QStringLiteral("view.home")));
    secondButton->setCurrentIndex(0); // None
  }
  if (spaceSpeed) spaceSpeed->setValue(200);
  if (reverseTx) reverseTx->setChecked(true);
  if (rollOn) rollOn->setChecked(false);
  if (lockRotation) lockRotation->setChecked(true);
  CHECK(form.chosen().spaceMouse.speed == 2.0 && form.chosen().spaceMouse.reversed[0] &&
        !form.chosen().spaceMouse.axisOn[5] && form.chosen().spaceMouse.lockRotation);
  CHECK(form.chosen().spaceMouse.buttons == (QStringList{QStringLiteral("view.home"), QString()}));
  // Its cross-talk filter (mitcad#1720): 50 % by default, Off at 0, waiting
  // while Dominant axis only is on.
  auto* crossTalk = form.findChild<QSpinBox*>(QStringLiteral("navigationSpaceMouseCrossTalk"));
  auto* dominant = form.findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseDominant"));
  CHECK(crossTalk && dominant);
  if (crossTalk && dominant) {
    CHECK(crossTalk->value() == 50 && crossTalk->isEnabled() && crossTalk->maximum() == kSpaceMouseCrossTalkMax);
    crossTalk->setValue(0);
    CHECK(crossTalk->text() == QStringLiteral("Off") && form.chosen().spaceMouse.crossTalk == 0);
    crossTalk->setValue(85);
    CHECK(form.chosen().spaceMouse.crossTalk == 85);
    dominant->setChecked(true);
    CHECK(!crossTalk->isEnabled() && form.chosen().spaceMouse.dominantAxis);
    dominant->setChecked(false);
    CHECK(crossTalk->isEnabled());
  }
  // Its Navigation mode and Lock horizon (mitcad#978): Object and off by
  // default, Lock horizon apart from the mouse's Constrained orbit.
  auto* spaceMode = form.findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseMode"));
  auto* lockHorizon = form.findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseLockHorizon"));
  CHECK(spaceMode && lockHorizon);
  if (spaceMode && lockHorizon) {
    CHECK(spaceMode->count() == 3 && spaceMode->currentData().toInt() == int(SpaceMouseMode::Object));
    CHECK(spaceMode->itemText(0) == QStringLiteral("Object") && spaceMode->itemText(1) == QStringLiteral("Camera") &&
          spaceMode->itemText(2) == QStringLiteral("Fly"));
    CHECK(!lockHorizon->isChecked() && lockHorizon->text() == QStringLiteral("Lock horizon"));
    // Its Orbit center (mitcad#4007): Model by default, Selection chosen,
    // in the Navigation mode's row, waiting while Camera or Fly is chosen.
    auto* spaceCenter = form.findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseOrbitCenter"));
    CHECK(spaceCenter != nullptr);
    if (spaceCenter != nullptr) {
      CHECK(spaceCenter->count() == 2 && spaceCenter->itemText(0) == QStringLiteral("Model") &&
            spaceCenter->itemText(1) == QStringLiteral("Selection"));
      CHECK(spaceCenter->currentData().toInt() == int(SpaceMouseOrbitCenter::Model) && spaceCenter->isEnabled());
      CHECK(form.chosen().spaceMouse.orbitCenter == SpaceMouseOrbitCenter::Model);
      spaceCenter->setCurrentIndex(spaceCenter->findData(int(SpaceMouseOrbitCenter::Selection)));
      CHECK(form.chosen().spaceMouse.orbitCenter == SpaceMouseOrbitCenter::Selection);
      spaceMode->setCurrentIndex(spaceMode->findData(int(SpaceMouseMode::Fly)));
      CHECK(!spaceCenter->isEnabled());
      spaceMode->setCurrentIndex(spaceMode->findData(int(SpaceMouseMode::Object)));
      CHECK(spaceCenter->isEnabled());
    }
    spaceMode->setCurrentIndex(spaceMode->findData(int(SpaceMouseMode::Camera)));
    CHECK(spaceCenter == nullptr || !spaceCenter->isEnabled());
    lockHorizon->setChecked(true);
    if (orbitStyle) orbitStyle->setCurrentIndex(orbitStyle->findData(int(OrbitStyle::TrackballClassic)));
  }
  CHECK(form.chosen().spaceMouse.mode == SpaceMouseMode::Camera && form.chosen().spaceMouse.lockHorizon &&
        !form.chosen().constrainedOrbit() && form.chosen().orbitStyle == OrbitStyle::TrackballClassic);

  // Save and reload the widget's actual choices in an isolated settings file.
  QTemporaryDir folder;
  CHECK(folder.isValid());
  if (folder.isValid()) {
    const QString path = folder.filePath(QStringLiteral("navigation.ini"));
    {
      QSettings store(path, QSettings::IniFormat);
      saveNavigationDetails(store, form.chosen());
      store.setValue(QStringLiteral("view/navigationScheme"), QStringLiteral("custom"));
      store.sync();
      CHECK(store.status() == QSettings::NoError);
    }
    NavigationSettings loaded;
    loaded.scheme = NavigationScheme::Custom;
    {
      QSettings store(path, QSettings::IniFormat);
      loadNavigationDetails(store, loaded);
    }
    NavigationPreferences reopened(loaded, schemes);
    CHECK(reopened.chosen().zoomSpeed == 1.5);
    CHECK(reopened.chosen().turnStep == 30.0);
    auto* reopenedStep = reopened.findChild<QSpinBox*>(QStringLiteral("navigationTurnStep"));
    CHECK(reopenedStep && reopenedStep->value() == 30);
    auto* reopenedTurntable = reopened.findChild<QSpinBox*>(QStringLiteral("navigationTurntableSpeed"));
    CHECK(reopened.chosen().turntableSpeed == 90.0 && reopenedTurntable && reopenedTurntable->value() == 90);
    CHECK(reopened.chosen().orbitCenter == OrbitCenter::Cursor);
    auto* reopenedCenter = reopened.findChild<QComboBox*>(QStringLiteral("navigationOrbitCenter"));
    CHECK(reopenedCenter && reopenedCenter->currentData().toInt() == int(OrbitCenter::Cursor));
    CHECK(!reopened.chosen().reversePanHorizontal && reopened.chosen().reversePanVertical &&
          reopened.chosen().reverseScrollOrbit);
    auto* reopenedY = reopened.findChild<QCheckBox*>(QStringLiteral("navigationReversePanVertical"));
    auto* reopenedX = reopened.findChild<QCheckBox*>(QStringLiteral("navigationReversePanHorizontal"));
    CHECK(reopenedY && reopenedY->isChecked() && reopenedX && !reopenedX->isChecked());
    auto* reopenedKeepZoom = reopened.findChild<QCheckBox*>(QStringLiteral("navigationKeepZoomOnFaces"));
    CHECK(reopened.chosen().keepZoomOnFaces && reopenedKeepZoom && reopenedKeepZoom->isChecked());
    auto* reopenedAccepts = reopened.findChild<QCheckBox*>(QStringLiteral("navigationMiddleClickAccepts"));
    CHECK(reopened.chosen().middleClickAccepts && reopenedAccepts && reopenedAccepts->isChecked()); // mitcad#4136
    auto* reopenedRoll = reopened.findChild<QCheckBox*>(QStringLiteral("navigationOrbitEdgeRoll"));
    CHECK(reopened.chosen().orbitEdgeRoll && reopenedRoll && reopenedRoll->isChecked()); // mitcad#5006
    // The orbit style is kept (mitcad#5956), and Constrained orbit off beside it.
    auto* reopenedStyle = reopened.findChild<QComboBox*>(QStringLiteral("navigationOrbitStyle"));
    CHECK(reopened.chosen().orbitStyle == OrbitStyle::TrackballClassic && reopenedStyle &&
          reopenedStyle->currentData().toInt() == int(OrbitStyle::TrackballClassic));
    {
      QSettings store(path, QSettings::IniFormat);
      CHECK(store.value(QStringLiteral("view/orbitStyle")).toString() == QStringLiteral("trackballClassic") &&
            !store.value(QStringLiteral("view/constrainedOrbit")).toBool());
    }
    // Settings from before the orbit style: Constrained orbit on opens with
    // Turntable (Z stays up), off with Free.
    for (const bool constrainedBefore : {true, false}) {
      const QString older = folder.filePath(constrainedBefore ? QStringLiteral("older-on.ini")
                                                              : QStringLiteral("older-off.ini"));
      NavigationSettings upgraded;
      {
        QSettings store(older, QSettings::IniFormat);
        store.setValue(QStringLiteral("view/constrainedOrbit"), constrainedBefore);
        loadNavigationDetails(store, upgraded);
      }
      const OrbitStyle expected = constrainedBefore ? OrbitStyle::Turntable : OrbitStyle::Free;
      CHECK(upgraded.orbitStyle == expected && upgraded.constrainedOrbit() == constrainedBefore);
      NavigationPreferences upgradedPage(upgraded, schemes);
      auto* upgradedStyle = upgradedPage.findChild<QComboBox*>(QStringLiteral("navigationOrbitStyle"));
      CHECK(upgradedStyle && upgradedStyle->currentData().toInt() == int(expected));
    }
    CHECK(reopened.chosen().spaceMouse.speed == 2.0 && reopened.chosen().spaceMouse.reversed[0] &&
          !reopened.chosen().spaceMouse.axisOn[5] && reopened.chosen().spaceMouse.lockRotation);
    CHECK(reopened.chosen().spaceMouse.buttons == (QStringList{QStringLiteral("view.home"), QString()}));
    CHECK(reopened.chosen().spaceMouse.mode == SpaceMouseMode::Camera && reopened.chosen().spaceMouse.lockHorizon);
    auto* reopenedCrossTalk = reopened.findChild<QSpinBox*>(QStringLiteral("navigationSpaceMouseCrossTalk"));
    CHECK(reopened.chosen().spaceMouse.crossTalk == 85 && reopenedCrossTalk && reopenedCrossTalk->value() == 85);
    auto* reopenedMode = reopened.findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseMode"));
    auto* reopenedHorizon = reopened.findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseLockHorizon"));
    CHECK(reopenedMode && reopenedMode->currentData().toInt() == int(SpaceMouseMode::Camera));
    CHECK(reopenedHorizon && reopenedHorizon->isChecked());
    // Orbit center Selection kept (mitcad#4007), shown waiting in Camera.
    CHECK(reopened.chosen().spaceMouse.orbitCenter == SpaceMouseOrbitCenter::Selection);
    auto* reopenedSpaceCenter = reopened.findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseOrbitCenter"));
    CHECK(reopenedSpaceCenter &&
          reopenedSpaceCenter->currentData().toInt() == int(SpaceMouseOrbitCenter::Selection) &&
          !reopenedSpaceCenter->isEnabled());
    auto* reopenedSecond = reopened.findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseButton1"));
    CHECK(reopenedSecond && reopenedSecond->currentIndex() == 0);
    CHECK(navigationAction(reopened.chosen(), NavigationInput::TrackpadScroll, Qt::ShiftModifier) == NavigationAction::Orbit);
    CHECK(navigationAction(reopened.chosen(), NavigationInput::LeftButton, Qt::NoModifier) == NavigationAction::None);
    CHECK(reopened.findChild<QComboBox*>(QStringLiteral("navigationScheme"))->currentData().toInt() == int(NavigationScheme::Custom));

    // Lock Rotation's toggle and a device's default button outside the page
    // (mitcad#1910): its check box and button choices follow without a
    // change of its own, and its next change keeps them.
    int reopenedChanges = 0;
    reopened.changed = [&reopenedChanges] { ++reopenedChanges; };
    SpaceMouseSettings outside = reopened.chosen().spaceMouse;
    outside.lockRotation = false;
    outside.buttons = QStringList{QStringLiteral("view.fit"), QStringLiteral("view.space_mouse_lock_rotation")};
    reopened.followSpaceMouse(outside);
    auto* reopenedLock = reopened.findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseLockRotation"));
    auto* reopenedFirst = reopened.findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseButton0"));
    CHECK(reopenedChanges == 0 && reopenedLock && !reopenedLock->isChecked());
    CHECK(!reopened.chosen().spaceMouse.lockRotation && reopened.chosen().spaceMouse.buttons == outside.buttons);
    CHECK(reopenedFirst && reopenedFirst->currentData().toString() == QStringLiteral("view.fit"));
    CHECK(reopenedSecond &&
          reopenedSecond->currentData().toString() == QStringLiteral("view.space_mouse_lock_rotation"));
    if (reopenedHorizon) reopenedHorizon->setChecked(false);
    CHECK(reopenedChanges == 1 && !reopened.chosen().spaceMouse.lockRotation &&
          reopened.chosen().spaceMouse.buttons == outside.buttons);
  }

  // The Navigation group in Preferences (mitcad#2561, GitHub
  // mitcad/Mitcad#738): its tabs stand as far inside the group's frame as
  // a neighbouring group's form does, on the sides and below, in the
  // dialog's titled group and in the Settings window's plain area; the
  // bindings table keeps its minimum in the lowest group and takes the
  // height a taller one gives.
  for (const bool titled : {true, false}) {
    std::unique_ptr<QWidget> group(titled ? new QGroupBox(QStringLiteral("Navigation")) : new QWidget);
    auto* groupLayout = new QVBoxLayout(group.get());
    insetPreferencesGroup(groupLayout, titled);
    auto* page = new NavigationPreferences(initial, schemes);
    groupLayout->addWidget(page);
    std::unique_ptr<QWidget> neighbour(titled ? new QGroupBox(QStringLiteral("Assembly")) : new QWidget);
    auto* neighbourForm = new QFormLayout(neighbour.get());
    auto* neighbourChoice = new QComboBox;
    neighbourChoice->addItem(QStringLiteral("Ask"));
    neighbourForm->addRow(QStringLiteral("Joints:"), neighbourChoice);
    const QMargins expected = neighbourForm->contentsMargins();
    const QMargins inset = groupLayout->contentsMargins();
    CHECK(expected.left() > 0 && expected.right() > 0 && expected.bottom() > 0);
    CHECK(inset.left() == expected.left() && inset.right() == expected.right() &&
          inset.bottom() == expected.bottom());
    CHECK(inset.top() == (titled ? 0 : expected.top()));

    group->setAttribute(Qt::WA_DontShowOnScreen);
    neighbour->setAttribute(Qt::WA_DontShowOnScreen);
    neighbour->resize(900, neighbour->sizeHint().height());
    neighbour->show();
    // As low as a Preferences page goes: its wrapped labels counted at
    // this width (PreferencesPageContent, mitcad#1400).
    group->resize(900, std::max(group->minimumSizeHint().height(), groupLayout->totalMinimumHeightForWidth(900)));
    group->show();
    QCoreApplication::processEvents(QEventLoop::ExcludeUserInputEvents);
    auto* tabs = page->findChild<QTabWidget*>(QStringLiteral("navigationTabs"));
    auto* bindingsTable = page->findChild<QTableWidget*>(QStringLiteral("navigationBindings"));
    auto* shortcuts = page->findChild<QComboBox*>(QStringLiteral("navigationScheme"));
    CHECK(tabs && bindingsTable && shortcuts);
    if (!tabs || !bindingsTable || !shortcuts) break;
    const QRect inside = group->contentsRect();
    const QRect tabsAt(tabs->mapTo(group.get(), QPoint(0, 0)), tabs->size());
    // The neighbour's label starts its form's margin inside its frame.
    auto* neighbourLabel = neighbourForm->labelForField(neighbourChoice);
    CHECK(neighbourLabel != nullptr);
    if (neighbourLabel) {
      CHECK(tabsAt.left() - inside.left() == neighbourLabel->x() - neighbour->contentsRect().left());
    }
    CHECK(tabsAt.left() - inside.left() >= expected.left());
    CHECK(inside.right() - tabsAt.right() >= expected.right());
    CHECK(inside.bottom() - tabsAt.bottom() >= expected.bottom());
    CHECK(shortcuts->mapTo(group.get(), QPoint(0, 0)).x() - inside.left() >= expected.left());
    // The lowest group: the table at its minimum at least.
    CHECK(bindingsTable->height() >= NavigationBindingsTable::kMinimumHeight);
    const int lowest = bindingsTable->height();
    group->resize(900, group->height() + 160);
    QCoreApplication::processEvents(QEventLoop::ExcludeUserInputEvents);
    CHECK(bindingsTable->height() >= lowest + 150);
    // The 3D Mouse tab inside the same inset.
    tabs->setCurrentIndex(1);
    QCoreApplication::processEvents(QEventLoop::ExcludeUserInputEvents);
    if (QWidget* spacePage = tabs->currentWidget()) {
      // The group as it is now, 160 px taller: the shown page fills the
      // taller tabs (on macOS the hidden page already had their size).
      const QRect taller = group->contentsRect();
      const QPoint spaceAt = spacePage->mapTo(group.get(), QPoint(0, 0));
      CHECK(spaceAt.x() - taller.left() >= expected.left());
      CHECK(taller.right() - (spaceAt.x() + spacePage->width() - 1) >= expected.right());
      CHECK(taller.bottom() - (spaceAt.y() + spacePage->height() - 1) >= expected.bottom());
    } else {
      CHECK(tabs->currentWidget() != nullptr);
    }
    group->hide();
    neighbour->hide();
  }

  // Pointer moves with every button up (mitcad#2784): the Move without a
  // click preset lists its rows, the row without a key is reserved for the
  // hover, an edited row makes Custom, and the table survives a restart.
  {
    QVector<QPair<NavigationScheme, QString>> withMove = schemes;
    withMove.insert(withMove.size() - 1, {NavigationScheme::PointerMove, QStringLiteral("Move without a click")});
    NavigationSettings moves;
    moves.scheme = NavigationScheme::PointerMove;
    NavigationPreferences page(moves, withMove);
    auto* moveScheme = page.findChild<QComboBox*>(QStringLiteral("navigationScheme"));
    auto* moveSeed = page.findChild<QComboBox*>(QStringLiteral("navigationStartFrom"));
    auto* moveTable = page.findChild<QTableWidget*>(QStringLiteral("navigationBindings"));
    auto* moveGuide = page.findChild<QWidget*>(QStringLiteral("navigationVisualGuide"));
    CHECK(moveScheme && moveSeed && moveTable && moveGuide);
    if (moveScheme && moveSeed && moveTable && moveGuide) {
      CHECK(moveScheme->currentData().toInt() == int(NavigationScheme::PointerMove));
      CHECK(moveSeed->findData(int(NavigationScheme::PointerMove)) >= 0);
      const QString described = moveGuide->accessibleDescription();
      CHECK(described.contains(QStringLiteral("Shift + Pointer move: Pan")));
      CHECK(described.contains(QStringLiteral("Two-finger scroll: Pan")));
      const auto rows = navigationBindings(NavigationScheme::PointerMove);
      CHECK(moveTable->rowCount() == rows.size());
      int plain = -1;
      int ctrl = -1;
      for (int row = 0; row < rows.size() && row < moveTable->rowCount(); ++row) {
        if (rows[row].input != NavigationInput::PointerMove) continue;
        auto* label = moveTable->item(row, 0);
        auto* editor = qobject_cast<QComboBox*>(moveTable->cellWidget(row, 1));
        CHECK(label && label->text().contains(QStringLiteral("Pointer move")) && editor);
        if (rows[row].modifiers == Qt::NoModifier) plain = row;
        if (rows[row].modifiers == Qt::ControlModifier) ctrl = row;
      }
      CHECK(plain >= 0 && ctrl >= 0);
      if (plain >= 0) {
        auto* editor = qobject_cast<QComboBox*>(moveTable->cellWidget(plain, 1));
        CHECK(editor && !editor->isEnabled());
        CHECK(moveTable->item(plain, 0)->text().contains(QStringLiteral("(reserved)")));
      }
      if (ctrl >= 0) {
        auto* editor = qobject_cast<QComboBox*>(moveTable->cellWidget(ctrl, 1));
        CHECK(editor && editor->isEnabled());
        if (editor) editor->setCurrentIndex(editor->findData(int(NavigationAction::Orbit)));
      }
      const NavigationSettings edited = page.chosen();
      CHECK(edited.scheme == NavigationScheme::Custom);
      CHECK(navigationAction(edited, NavigationInput::PointerMove, Qt::ControlModifier) == NavigationAction::Orbit);
      CHECK(navigationAction(edited, NavigationInput::PointerMove, Qt::ShiftModifier) == NavigationAction::Pan);
      CHECK(navigationAction(edited, NavigationInput::PointerMove, Qt::NoModifier) == NavigationAction::None);
      QTemporaryDir movesFolder;
      CHECK(movesFolder.isValid());
      if (movesFolder.isValid()) {
        const QString path = movesFolder.filePath(QStringLiteral("navigation.ini"));
        {
          QSettings store(path, QSettings::IniFormat);
          saveNavigationDetails(store, edited);
          store.sync();
          CHECK(store.status() == QSettings::NoError);
        }
        NavigationSettings restarted;
        restarted.scheme = NavigationScheme::Custom;
        {
          QSettings store(path, QSettings::IniFormat);
          loadNavigationDetails(store, restarted);
        }
        CHECK(navigationAction(restarted, NavigationInput::PointerMove, Qt::ControlModifier) ==
              NavigationAction::Orbit);
        CHECK(navigationAction(restarted, NavigationInput::PointerMove, Qt::ShiftModifier) == NavigationAction::Pan);
        CHECK(navigationAction(restarted, NavigationInput::PointerMove, Qt::AltModifier) == NavigationAction::Orbit);
        CHECK(navigationAction(restarted, NavigationInput::PointerMove, Qt::ControlModifier | Qt::ShiftModifier) ==
              NavigationAction::Zoom);
      }
    }
  }

  // The named presets (mitcad#3138): listed after the schemes and before
  // Custom by their abbreviations and summaries (mitcad#3610), each with a
  // tooltip and in Start from too; one chosen (also by keyboard) applies
  // its scheme, the table and the guide show its rows (CA's middle and
  // right button's); the scheme chosen before comes
  // back by its name; editing a preset's row makes Custom without a preset;
  // a preset survives a restart and a scheme chosen by its name forgets it.
  {
    NavigationSettings start;
    start.scheme = NavigationScheme::MiddlePan;
    NavigationPreferences page(start, schemes);
    auto* list = page.findChild<QComboBox*>(QStringLiteral("navigationScheme"));
    auto* from = page.findChild<QComboBox*>(QStringLiteral("navigationStartFrom"));
    auto* rowsTable = page.findChild<QTableWidget*>(QStringLiteral("navigationBindings"));
    auto* presetGuide = page.findChild<QWidget*>(QStringLiteral("navigationVisualGuide"));
    CHECK(list && from && rowsTable && presetGuide);
    if (list && from && rowsTable && presetGuide) {
      // The list is called Mouse mapping (mitcad#3610, GitHub
      // mitcad/Mitcad#1209), its label and its accessible name; Custom
      // bindings and Start from stay.
      bool labelled = false;
      bool customLabel = false;
      for (const QLabel* label : page.findChildren<QLabel*>()) {
        if (label->buddy() == list) labelled = label->text() == QStringLiteral("Mouse mapping:");
        if (label->text() == QStringLiteral("Custom bindings:")) customLabel = true;
        CHECK(label->text() != QStringLiteral("Pan, zoom, orbit shortcuts:"));
      }
      CHECK(labelled && customLabel);
      CHECK(list->accessibleName() == QStringLiteral("Mouse mapping"));
      CHECK(!list->toolTip().isEmpty() && list->toolTip().size() <= 100);
      int last = -1;
      for (const NavigationPresetSpec& spec : kNavigationPresets) {
        const QString label = QLatin1String(spec.label);
        // Its abbreviation and a short summary of its pan, orbit and zoom,
        // readable by keyboard; no wider than the longest scheme name
        // (Trackpad's, 60 characters), so that the list grows no wider.
        const QString text = navigationPresetChoiceText(spec);
        CHECK(text.startsWith(label + QStringLiteral(" (")) && text.endsWith(QStringLiteral(")")));
        CHECK(text.contains(QStringLiteral("pans")) && text.contains(QStringLiteral("orbits")));
        CHECK(text.size() <= 60);
        const int index = list->findText(text);
        CHECK(index > last); // in their order
        CHECK(index < list->findText(QStringLiteral("Custom")));
        CHECK(list->findText(label) < 0); // not by the abbreviation alone
        CHECK(!list->itemData(index, Qt::ToolTipRole).toString().isEmpty());
        CHECK(navigationPresetTip(spec.preset).size() <= 100);
        CHECK(from->findText(text) >= 0);
        last = index;
        list->setCurrentIndex(index);
        const NavigationSettings chosen = page.chosen();
        CHECK(chosen.scheme == spec.scheme && chosen.preset == spec.preset);
        CHECK(rowsTable->rowCount() == navigationBindings(spec.scheme).size());
        // No preset binds a left drag without a key.
        CHECK(navigationAction(chosen, NavigationInput::LeftButton, Qt::NoModifier) == NavigationAction::None);
      }
      // SW and I are earlier schemes; the others have their own.
      CHECK(navigationPresetSpec(NavigationPreset::Sw)->scheme == NavigationScheme::MiddleOrbit);
      CHECK(navigationPresetSpec(NavigationPreset::I)->scheme == NavigationScheme::MiddlePanF4);
      // The summaries tell the presets apart.
      for (const NavigationPresetSpec& a : kNavigationPresets) {
        for (const NavigationPresetSpec& b : kNavigationPresets) {
          const QString summaryA = navigationPresetChoiceText(a).mid(int(qstrlen(a.label)));
          const QString summaryB = navigationPresetChoiceText(b).mid(int(qstrlen(b.label)));
          if (a.preset != b.preset) CHECK(summaryA != summaryB);
        }
      }
      // SW as the reporter's example reads it.
#ifndef Q_OS_MACOS
      CHECK(navigationPresetChoiceText(*navigationPresetSpec(NavigationPreset::Sw)) ==
            QStringLiteral("SW (middle orbits, Ctrl pans, Shift zooms)"));
#endif
      list->setCurrentIndex(list->findText(navigationPresetChoiceText(*navigationPresetSpec(NavigationPreset::Ca))));
      CHECK(presetGuide->accessibleDescription().contains(QStringLiteral("Middle + right drag: Orbit")));
      CHECK(presetGuide->accessibleDescription().contains(QStringLiteral("Middle drag after a right tap: Zoom")));
      list->setCurrentIndex(list->findText(QStringLiteral("Middle pan")));
      CHECK(page.chosen().scheme == NavigationScheme::MiddlePan && page.chosen().preset == NavigationPreset::None);
      CHECK(rowsTable->rowCount() == navigationBindings(NavigationScheme::MiddlePan).size());
      // By keyboard (mitcad#3610): typing a preset's first letter in the
      // closed list chooses it in one step, the table showing its rows.
      {
        QKeyEvent press(QEvent::KeyPress, Qt::Key_B, Qt::NoModifier, QStringLiteral("b"));
        QCoreApplication::sendEvent(list, &press);
        CHECK(list->currentText() == navigationPresetChoiceText(*navigationPresetSpec(NavigationPreset::Bl)));
        CHECK(page.chosen().scheme == NavigationScheme::MiddleOrbitShiftPan &&
              page.chosen().preset == NavigationPreset::Bl);
        CHECK(rowsTable->rowCount() == navigationBindings(NavigationScheme::MiddleOrbitShiftPan).size());
        CHECK(presetGuide->accessibleDescription().contains(QStringLiteral("Middle drag: Orbit")));
      }
      list->setCurrentIndex(list->findText(navigationPresetChoiceText(*navigationPresetSpec(NavigationPreset::Bl))));
      // A preset's row edited: Custom, its other rows kept.
      const auto blRows = navigationBindings(NavigationScheme::MiddleOrbitShiftPan);
      for (int row = 0; row < blRows.size(); ++row) {
        if (blRows[row].input == NavigationInput::RightButton && blRows[row].modifiers == Qt::NoModifier) {
          auto* editor = qobject_cast<QComboBox*>(rowsTable->cellWidget(row, 1));
          CHECK(editor != nullptr);
          if (editor) editor->setCurrentIndex(editor->findData(int(NavigationAction::Pan)));
        }
      }
      const NavigationSettings edited = page.chosen();
      CHECK(edited.scheme == NavigationScheme::Custom && edited.preset == NavigationPreset::None);
      CHECK(navigationAction(edited, NavigationInput::RightButton, Qt::NoModifier) == NavigationAction::Pan);
      CHECK(navigationAction(edited, NavigationInput::MiddleButton, Qt::ShiftModifier) == NavigationAction::Pan);
      CHECK(navigationAction(edited, NavigationInput::MiddleButton, Qt::NoModifier) == NavigationAction::Orbit);
    }
    // A page opened with a preset shows it; its Start from too.
    NavigationSettings withPreset;
    withPreset.scheme = NavigationScheme::MiddleOrbit;
    withPreset.preset = NavigationPreset::Sw;
    NavigationPreferences reopened(withPreset, schemes);
    auto* reopenedList = reopened.findChild<QComboBox*>(QStringLiteral("navigationScheme"));
    auto* reopenedFrom = reopened.findChild<QComboBox*>(QStringLiteral("navigationStartFrom"));
    const QString swText = navigationPresetChoiceText(*navigationPresetSpec(NavigationPreset::Sw));
    CHECK(reopenedList && reopenedList->currentText() == swText);
    CHECK(reopenedFrom && reopenedFrom->currentText() == swText);
    CHECK(reopened.chosen().scheme == NavigationScheme::MiddleOrbit &&
          reopened.chosen().preset == NavigationPreset::Sw);
    // The same scheme by its own name.
    withPreset.preset = NavigationPreset::None;
    NavigationPreferences byName(withPreset, schemes);
    auto* byNameList = byName.findChild<QComboBox*>(QStringLiteral("navigationScheme"));
    CHECK(byNameList && byNameList->currentText() == QStringLiteral("Middle orbit"));
    // A saved Custom table reopens as Custom with its rows (mitcad#3610).
    NavigationSettings custom;
    custom.scheme = NavigationScheme::Custom;
    custom.customBindings = navigationBindings(NavigationScheme::MiddleOrbitShiftPan);
    NavigationPreferences customPage(custom, schemes);
    auto* customList = customPage.findChild<QComboBox*>(QStringLiteral("navigationScheme"));
    auto* customTable = customPage.findChild<QTableWidget*>(QStringLiteral("navigationBindings"));
    CHECK(customList && customList->currentText() == QStringLiteral("Custom"));
    CHECK(customPage.chosen().scheme == NavigationScheme::Custom &&
          customPage.chosen().preset == NavigationPreset::None);
    CHECK(customTable && customTable->rowCount() == custom.customBindings.size());
  }
  // Ignore weaker axes at Off and Dominant axis only unticked (mitcad#5095,
  // GitHub mitcad/Mitcad#1689): both reach the settings at once, hold
  // through a save and a reload (a restart), and the reopened tab shows
  // them so.
  {
    NavigationSettings saved;
    saved.spaceMouse.dominantAxis = true;
    saved.spaceMouse.crossTalk = 85;
    NavigationPreferences page(saved, schemes);
    int pageChanges = 0;
    page.changed = [&pageChanges] { ++pageChanges; };
    auto* pageCrossTalk = page.findChild<QSpinBox*>(QStringLiteral("navigationSpaceMouseCrossTalk"));
    auto* pageDominant = page.findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseDominant"));
    CHECK(pageCrossTalk && pageDominant);
    if (pageCrossTalk && pageDominant) {
      CHECK(pageDominant->isChecked() && !pageCrossTalk->isEnabled());
      pageDominant->setChecked(false);
      CHECK(pageCrossTalk->isEnabled() && !page.chosen().spaceMouse.dominantAxis);
      pageCrossTalk->setValue(0);
      CHECK(pageCrossTalk->text() == QStringLiteral("Off") && page.chosen().spaceMouse.crossTalk == 0);
      CHECK(pageChanges >= 2);
    }
    QTemporaryDir offFolder;
    CHECK(offFolder.isValid());
    if (offFolder.isValid()) {
      const QString path = offFolder.filePath(QStringLiteral("off.ini"));
      {
        QSettings store(path, QSettings::IniFormat);
        saveNavigationDetails(store, page.chosen());
        store.sync();
        CHECK(store.value(QStringLiteral("view/spaceMouseCrossTalk")).toInt() == 0);
        CHECK(!store.value(QStringLiteral("view/spaceMouseDominantAxis")).toBool());
      }
      NavigationSettings restarted;
      {
        QSettings store(path, QSettings::IniFormat);
        loadNavigationDetails(store, restarted);
      }
      CHECK(restarted.spaceMouse.crossTalk == 0 && !restarted.spaceMouse.dominantAxis);
      NavigationPreferences reopenedOff(restarted, schemes);
      auto* offCrossTalk = reopenedOff.findChild<QSpinBox*>(QStringLiteral("navigationSpaceMouseCrossTalk"));
      auto* offDominant = reopenedOff.findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseDominant"));
      CHECK(offCrossTalk && offCrossTalk->value() == 0 && offCrossTalk->text() == QStringLiteral("Off") &&
            offCrossTalk->isEnabled());
      CHECK(offDominant && !offDominant->isChecked());
    }
    // The driver's own Dominant hint: only while the driver's Dominant
    // could not be turned off for MitCad.
    CHECK(page.findChild<QLabel*>(QStringLiteral("navigationSpaceMouseDriverDominantHint")) == nullptr);
    spaceMouseStatus().driverDominant = true;
    NavigationPreferences hinted(saved, schemes);
    auto* hint = hinted.findChild<QLabel*>(QStringLiteral("navigationSpaceMouseDriverDominantHint"));
    spaceMouseStatus().driverDominant = false;
    CHECK(hint && hint->text().contains(QStringLiteral("turn off Dominant")) && hint->wordWrap());
  }
  // The 3D Mouse tab's Action column (mitcad#6563): a list per axis with
  // the view's six motions, each axis its own by default; a choice is a
  // change at once, leaves On and Reverse alone, and holds through a save
  // and a reload.
  {
    const QStringList motions{QStringLiteral("Pan left and right"),   QStringLiteral("Pan up and down"),
                              QStringLiteral("Zoom (pull and push)"), QStringLiteral("Tilt forward and back"),
                              QStringLiteral("Spin"),                 QStringLiteral("Roll sideways")};
    const auto actionOf = [](const NavigationPreferences& page, int axis) {
      return page.findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseAction%1").arg(axis));
    };
    NavigationPreferences page(NavigationSettings(), schemes);
    int pageChanges = 0;
    page.changed = [&pageChanges] { ++pageChanges; };
    bool heading = false;
    const QList<QLabel*> labels = page.findChildren<QLabel*>();
    for (const QLabel* label : labels) {
      heading = heading || label->text() == QStringLiteral("Action");
    }
    CHECK(heading);
    for (int axis = 0; axis < 6; ++axis) {
      const QComboBox* action = actionOf(page, axis);
      CHECK(action != nullptr);
      if (action == nullptr) continue;
      QStringList offered;
      for (int row = 0; row < action->count(); ++row) offered << action->itemText(row);
      CHECK(offered == motions && action->currentText() == motions.at(axis));
      CHECK(action->accessibleName() == motions.at(axis) + QStringLiteral(" action"));
      CHECK(!action->toolTip().isEmpty() && action->toolTip().size() <= 100);
    }
    CHECK(actionOf(page, 6) == nullptr && page.chosen().spaceMouse.actions == kSpaceMouseOwnMotions);
    // The cap's roll set to pan.
    if (QComboBox* roll = actionOf(page, 5)) roll->setCurrentIndex(roll->findText(motions.at(0)));
    SpaceMouseActions expected = kSpaceMouseOwnMotions;
    expected[5] = SpaceMouseMotion::PanX;
    CHECK(pageChanges == 1 && page.chosen().spaceMouse.actions == expected);
    CHECK(page.chosen().spaceMouse.axisOn == SpaceMouseSettings().axisOn &&
          page.chosen().spaceMouse.reversed == SpaceMouseSettings().reversed);
    QTemporaryDir actionFolder;
    CHECK(actionFolder.isValid());
    if (actionFolder.isValid()) {
      const QString path = actionFolder.filePath(QStringLiteral("action.ini"));
      {
        QSettings store(path, QSettings::IniFormat);
        saveNavigationDetails(store, page.chosen());
      }
      NavigationSettings restarted;
      {
        QSettings store(path, QSettings::IniFormat);
        loadNavigationDetails(store, restarted);
      }
      NavigationPreferences reopenedPage(restarted, schemes);
      CHECK(reopenedPage.chosen().spaceMouse.actions == expected);
      for (int axis = 0; axis < 6; ++axis) {
        const QComboBox* action = actionOf(reopenedPage, axis);
        CHECK(action && action->currentText() == motions.at(axis == 5 ? 0 : axis));
      }
    }
  }
  return failures;
}
MITCAD_UNIT_TEST(navigationPreferencesTests);
