// SPDX-License-Identifier: MIT
// Settings sync in the app (mitcad#1959): the locks of an organization's
// settings profile on the pages of Preferences (one setting, a group, a
// setting with several controls, the line at the top of the page, a page
// without a locked setting left as it is), and a setting's value in words.
#include "UnitTests.hpp"
#include "cloud/SettingLocks.hpp"
#include "cloud/SettingNames.hpp"

#include <cstdio>

#include <QCheckBox>
#include <QComboBox>
#include <QJsonArray>
#include <QJsonValue>
#include <QLabel>
#include <QSpinBox>
#include <QString>
#include <QStringList>
#include <QVBoxLayout>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "settings_sync_1959.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QString text(const char* value) { return QString::fromUtf8(value); }

template <typename Control>
Control* control(QVBoxLayout* layout, const char* name) {
  auto* made = new Control;
  made->setObjectName(QLatin1String(name));
  layout->addWidget(made);
  return made;
}

void locks() {
  using namespace mitcad;
  const QStringList units{text("units/newDesigns")};
  const QStringList unitsGroup{text("units/*")};
  const QStringList mainLight{text("view/lights/main/on")};
  const QStringList lights{text("view/lights/*")};
  const QStringList grid{text("view/grid")};
  CHECK(settingLocked(text("units/newDesigns"), units));
  CHECK(!settingLocked(text("units/temperature"), units));
  CHECK(settingLocked(text("units/temperature"), unitsGroup));
  CHECK(!settingLocked(text("unitsOther/x"), unitsGroup));
  // A setting of a group that one control stands for.
  CHECK(settingLocked(text("view/lights/"), mainLight));
  CHECK(!settingLocked(text("view/grid"), QStringList()));
  CHECK(lockedSettingControls(units) == QStringList(text("newDesignUnits")));
  CHECK(lockedSettingControls(lights) == QStringList(text("light_*")));
  CHECK(lockedSettingControls(grid).isEmpty()); // the View menu's
  // The 3D mouse's switch is locked alone, its other settings with their
  // tab (mitcad#6362).
  const QStringList mouse{text("view/spaceMouse")};
  const QStringList mouseSpeed{text("view/spaceMouseSpeed")};
  const QStringList viewGroup{text("view/*")};
  CHECK(lockedSettingControls(mouse) == QStringList(text("navigationSpaceMouseOn")));
  CHECK(lockedSettingControls(mouseSpeed) == QStringList(text("navigationSpaceMouse")));
  CHECK(settingLocked(text("view/spaceMouse"), viewGroup));
  CHECK(settingLocked(text("view/spaceMouse*"), viewGroup));

  QWidget page;
  auto* layout = new QVBoxLayout(&page);
  auto* locked = control<QComboBox>(layout, "newDesignUnits");
  auto* open = control<QComboBox>(layout, "temperatureUnit");
  auto* light = control<QSpinBox>(layout, "light_main_intensity");
  showSettingLocks(&page, layout, units + lights, text("Workshop standard"));
  CHECK(!locked->isEnabled());
  CHECK(locked->toolTip() == text("Set by the organization's profile “Workshop standard”"));
  CHECK(open->isEnabled());
  CHECK(!light->isEnabled());
  auto* note = page.findChild<QLabel*>(text("preferencesLockedNote"));
  CHECK(note != nullptr);
  if (note != nullptr) {
    CHECK(layout->indexOf(note) == 0);
    CHECK(note->text().contains(text("“Workshop standard”")));
  }

  QWidget mousePage;
  auto* mouseLayout = new QVBoxLayout(&mousePage);
  auto* mouseTab = control<QWidget>(mouseLayout, "navigationSpaceMouse");
  auto* mouseTabLayout = new QVBoxLayout(mouseTab);
  auto* mouseOn = control<QCheckBox>(mouseTabLayout, "navigationSpaceMouseOn");
  auto* mouseMode = control<QComboBox>(mouseTabLayout, "navigationSpaceMouseMode");
  showSettingLocks(&mousePage, mouseLayout, mouse, text("Workshop standard"));
  CHECK(!mouseOn->isEnabled());
  CHECK(mouseOn->toolTip() == text("Set by the organization's profile “Workshop standard”"));
  CHECK(mouseMode->isEnabled());

  QWidget other;
  auto* otherLayout = new QVBoxLayout(&other);
  auto* box = control<QCheckBox>(otherLayout, "ghostInactive");
  showSettingLocks(&other, otherLayout, units, text("Workshop standard"));
  CHECK(box->isEnabled());
  CHECK(other.findChild<QLabel*>(text("preferencesLockedNote")) == nullptr);
}

void words() {
  using mitcad::settingValueText;
  CHECK(settingValueText(text("view/grid"), QJsonValue()) == text("Default"));
  CHECK(settingValueText(text("view/grid"), QJsonValue(true)) == text("On"));
  CHECK(settingValueText(text("view/grid"), QJsonValue(false)) == text("Off"));
  CHECK(settingValueText(text("assembly/jointNamesByType"), QJsonValue(true)) == text("On")); // mitcad#6355
  CHECK(settingValueText(text("assembly/motionLinkNamesByType"), QJsonValue(false)) == text("Off"));
  CHECK(settingValueText(text("autosave/minutes"), QJsonValue(5)) == text("5"));
  CHECK(settingValueText(text("appearance/theme"), text("dark")) == text("Dark"));
  CHECK(settingValueText(text("view/cubeProjection"), text("follow-view")) == text("Follow view"));
  CHECK(settingValueText(text("units/newDesigns"), text("mm")) == text("mm"));
  CHECK(settingValueText(text("view/hoverColor"), text("#ff8800")) == text("#ff8800"));
  CHECK(settingValueText(text("shortcuts/sketch.line"), text("L")) == text("L"));
  CHECK(settingValueText(text("shortcuts/sketch.line"), text("")) == text("None"));
  // The message band's time as Preferences lists it (mitcad#6438).
  CHECK(settingValueText(text("view/messageBandTime"), text("6s")) == text("6\u00a0s (warnings 10\u00a0s)"));
  CHECK(settingValueText(text("view/messageBandTime"), text("15s")) == text("15\u00a0s (warnings 25\u00a0s)"));
  CHECK(settingValueText(text("view/messageBandTime"), text("until-closed")) == text("Until closed"));
  CHECK(settingValueText(text("view/messageBandTime"), QJsonValue()) == text("Default"));
  // Nothing of a layout or a list is shown as it is stored.
  CHECK(settingValueText(text("commandLayout/user"), text("{\"tabs\":[]}")) == text("Custom"));
  const QJsonArray shops{text("one")};
  CHECK(settingValueText(text("suppliers/shops"), shops) == text("Custom"));
  CHECK(mitcad::settingName(text("Theme")) == text("Theme"));
}

} // namespace

int settingsSync1959Tests() {
  failures = 0;
  locks();
  words();
  return failures;
}

MITCAD_UNIT_TEST(settingsSync1959Tests);
