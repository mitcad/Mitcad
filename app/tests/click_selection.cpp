// SPDX-License-Identifier: MIT
// Click adds to the selection in the 3D view (mitcad#3242, GitHub
// mitcad/Mitcad#822; view/ClickSelection.hpp):
// - the setting: off when nothing is saved, on and off saved and read back,
//   a save that changes nothing reported as such;
// - the click rule MainWindow::onPicked follows outside command panels:
//   with the preference off a plain click replaces the selection and Ctrl
//   or Shift adds (in sketch mode too since mitcad#3607); on, a click that
//   picked something adds, one on empty space clears, Ctrl or Shift on empty
//   space keeps the selection; a window keeps its own rule either way.
#include "UnitTests.hpp"

#include <cstdio>
#include <initializer_list>

#include <QCoreApplication>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>
#include <QVariant>

#include "view/ClickSelection.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "click_selection.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kKey = QStringLiteral("view/clickAddsToSelection");

void settingTests() {
  const QVariant before = QSettings().value(kKey);
  QSettings().remove(kKey);

  // Off by default; saving off changes nothing.
  CHECK(!viewClickAddsToSelection());
  CHECK(!saveViewClickAddsToSelection(false));
  // On: saved and read back.
  CHECK(saveViewClickAddsToSelection(true));
  CHECK(QSettings().value(kKey).toBool());
  CHECK(viewClickAddsToSelection());
  CHECK(!saveViewClickAddsToSelection(true));
  // Off again (Restore Defaults saves off).
  CHECK(saveViewClickAddsToSelection(false));
  CHECK(!viewClickAddsToSelection());
  CHECK(!QSettings().value(kKey).toBool());

  if (before.isValid()) {
    QSettings().setValue(kKey, before);
  } else {
    QSettings().remove(kKey);
  }
}

ClickSelectionRule rule(bool sketching, bool window, bool clickAdds) {
  ClickSelectionRule r;
  r.sketching = sketching;
  r.window = window;
  r.clickAdds = clickAdds;
  return r;
}

const Qt::KeyboardModifiers kNone = Qt::NoModifier;
const Qt::KeyboardModifiers kCtrl = Qt::ControlModifier;
const Qt::KeyboardModifiers kShift = Qt::ShiftModifier;
const Qt::KeyboardModifiers kCtrlShift = Qt::ControlModifier | Qt::ShiftModifier;

// The 3D view outside sketches.
void viewTests() {
  // Off (the default): a plain click replaces, on an item or empty space;
  // Ctrl, Shift or both keep the selection to add or remove.
  const ClickSelectionRule off = rule(false, false, false);
  CHECK(!clickKeepsSelection(off, true, kNone));
  CHECK(!clickKeepsSelection(off, false, kNone));
  CHECK(clickKeepsSelection(off, true, kCtrl));
  CHECK(clickKeepsSelection(off, true, kShift));
  CHECK(clickKeepsSelection(off, true, kCtrlShift));
  CHECK(clickKeepsSelection(off, false, kCtrl));
  CHECK(clickKeepsSelection(off, false, kShift));
  // Alt alone is no adding key.
  CHECK(!clickKeepsSelection(off, true, Qt::AltModifier));

  // On: a plain click on an item adds (or removes what is selected); one
  // on empty space clears; Ctrl and Shift still add, and on empty space
  // keep the selection as before.
  const ClickSelectionRule on = rule(false, false, true);
  CHECK(clickKeepsSelection(on, true, kNone));
  CHECK(!clickKeepsSelection(on, false, kNone));
  CHECK(clickKeepsSelection(on, true, kCtrl));
  CHECK(clickKeepsSelection(on, true, kShift));
  CHECK(clickKeepsSelection(on, false, kCtrl));
  CHECK(clickKeepsSelection(on, false, kShift));
  CHECK(!clickKeepsSelection(on, false, Qt::AltModifier));

  // A window keeps its own rule with the preference on: plain replaces,
  // Ctrl or Shift adds.
  for (const bool clickAdds : {false, true}) {
    const ClickSelectionRule window = rule(false, true, clickAdds);
    CHECK(!clickKeepsSelection(window, true, kNone));
    CHECK(!clickKeepsSelection(window, false, kNone));
    CHECK(clickKeepsSelection(window, true, kCtrl));
    CHECK(clickKeepsSelection(window, true, kShift));
  }
}

// Sketch mode with no tool (mitcad#217, #1403, #3242). Shift adds or
// removes as Ctrl does (mitcad#3607, GitHub mitcad/Mitcad#1219); that Shift
// also widens the click to the filter's empty rows is the view's part.
void sketchTests() {
  // Off: a plain click replaces; Ctrl, Shift or both keep the selection to
  // add or remove, and on empty space keep it.
  const ClickSelectionRule off = rule(true, false, false);
  CHECK(!clickKeepsSelection(off, true, kNone));
  CHECK(!clickKeepsSelection(off, false, kNone));
  CHECK(clickKeepsSelection(off, true, kCtrl));
  CHECK(clickKeepsSelection(off, true, kShift));
  CHECK(clickKeepsSelection(off, true, kCtrlShift));
  CHECK(clickKeepsSelection(off, false, kCtrl));
  CHECK(clickKeepsSelection(off, false, kShift));
  CHECK(clickKeepsSelection(off, false, kCtrlShift));
  CHECK(!clickKeepsSelection(off, true, Qt::AltModifier));
  // On (the sketch's own preference): a click on an item adds, empty space
  // clears unless Ctrl or Shift is down.
  const ClickSelectionRule on = rule(true, false, true);
  CHECK(clickKeepsSelection(on, true, kNone));
  CHECK(clickKeepsSelection(on, true, kCtrl));
  CHECK(clickKeepsSelection(on, true, kShift));
  CHECK(clickKeepsSelection(on, true, kCtrlShift));
  CHECK(!clickKeepsSelection(on, false, kNone));
  CHECK(clickKeepsSelection(on, false, kCtrl));
  CHECK(clickKeepsSelection(on, false, kShift));
  CHECK(!clickKeepsSelection(on, false, Qt::AltModifier));
  // A window in a sketch adds with Ctrl or Shift, either preference.
  for (const bool clickAdds : {false, true}) {
    const ClickSelectionRule window = rule(true, true, clickAdds);
    CHECK(!clickKeepsSelection(window, true, kNone));
    CHECK(clickKeepsSelection(window, true, kCtrl));
    CHECK(clickKeepsSelection(window, true, kShift));
  }
}

} // namespace

int clickSelectionTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have: app.unit names no organization, and
  // QSettings' Windows registry then keeps nothing (0.81.0-rc1 on Windows).
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadClickSelectionTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadClickSelectionTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  settingTests();
  viewTests();
  sketchTests();
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(clickSelectionTests);
