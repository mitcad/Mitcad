// SPDX-License-Identifier: MIT
// A 3D mouse's physical buttons on Preferences' 3D Mouse tab (mitcad#2678,
// GitHub mitcad/Mitcad#772): the names of a known device's keys; a row
// added from a pressed button, which runs nothing, and from Add Button;
// Rotation Toggle on Lock Rotation, Fit on Fit and a numbered key on
// Isometric View in one profile with a SpaceMouse Enterprise's QuickView
// defaults, kept through a save and a reload and run by the controller;
// the padding an earlier SpaceMouse Pro binding left not keeping the
// Enterprise's defaults out; and a None chosen by the user kept.
#include "UnitTests.hpp"

#include <cstdint>
#include <cstdio>
#include <memory>
#include <utility>
#include <vector>

#include <QComboBox>
#include <QJsonArray>
#include <QJsonDocument>
#include <QPushButton>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTableWidget>
#include <QTemporaryDir>

#include "view/NavigationPreferences.hpp"
#include "view/SpaceMouseController.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "space_mouse_buttons.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

// The log lines written while a test runs.
QStringList& caught() {
  static QStringList lines;
  return lines;
}
void catchMessage(QtMsgType, const QMessageLogContext&, const QString& message) { caught().append(message); }

// A backend of the test's: no device at start; the test connects one and
// presses its buttons through the callbacks.
class TestBackend final : public mitcad::SpaceMouseBackend {
public:
  QString name() const override { return QStringLiteral("Test"); }
  bool start(QString&) override { return false; }
};

const QString kEnterprise = QStringLiteral("SpaceMouse Enterprise (HID 256f:c633)");
const QString kPro = QStringLiteral("SpaceMouse Pro (HID 046d:c62b)");

QVector<QPair<mitcad::NavigationScheme, QString>> schemes() {
  return {{mitcad::NavigationScheme::MiddlePan, QStringLiteral("Middle pan")},
          {mitcad::NavigationScheme::Custom, QStringLiteral("Custom")}};
}

// The commands the page offers, as ViewController offers them.
QVector<QPair<QString, QString>> offered() {
  return {{QStringLiteral("view.fit"), QStringLiteral("Fit")},
          {QStringLiteral("view.home"), QStringLiteral("Home")},
          {QStringLiteral("view.top"), QStringLiteral("Top View")},
          {QStringLiteral("view.bottom"), QStringLiteral("Bottom View")},
          {QStringLiteral("view.front"), QStringLiteral("Front View")},
          {QStringLiteral("view.back"), QStringLiteral("Back View")},
          {QStringLiteral("view.right"), QStringLiteral("Right View")},
          {QStringLiteral("view.left"), QStringLiteral("Left View")},
          {QStringLiteral("view.iso"), QStringLiteral("Isometric View")},
          {mitcad::spaceMouseLockRotationCommand(), QStringLiteral("Lock Rotation")}};
}

QComboBox* commandOf(QWidget& page, int button) {
  return page.findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseButton%1").arg(button));
}

// A command chosen in a row's list; an empty id is None, the first entry.
void choose(QComboBox* command, const QString& id) {
  if (command != nullptr) {
    command->setCurrentIndex(id.isEmpty() ? 0 : command->findData(id));
  }
}

// The buttons (0 the first) of the page's rows, in their order.
std::vector<int> rowsOf(QWidget& page) {
  std::vector<int> rows;
  auto* table = page.findChild<QTableWidget*>(QStringLiteral("navigationSpaceMouseButtons"));
  if (table == nullptr) {
    return rows;
  }
  const QString prefix = QStringLiteral("navigationSpaceMouseButton");
  for (int row = 0; row < table->rowCount(); ++row) {
    const QWidget* command = table->cellWidget(row, 1);
    rows.push_back(command != nullptr ? command->objectName().mid(prefix.size()).toInt() : -1);
  }
  return rows;
}

// A controller on a connection of its own with the test's backend; its
// settings, the commands it ran, and the clock of the QuickView keys.
struct Device {
  mitcad::SpaceMouseSettings settings;
  QStringList ran;
  int changes = 0;
  std::int64_t now = 1000;
  TestBackend* backend = nullptr;
  std::unique_ptr<mitcad::SpaceMouseController> controller;

  Device() {
    using namespace mitcad;
    SpaceMouseController::Hooks hooks;
    hooks.settings = [this] { return settings; };
    hooks.flat = [] { return false; };
    hooks.rates = [](const SpaceMouseRates&) {};
    hooks.runCommand = [this](const QString& id) { ran.append(id); };
    hooks.change = [this](const SpaceMouseSettings& changed) {
      settings = changed;
      ++changes;
    };
    hooks.now = [this] { return now; };
    controller = std::make_unique<SpaceMouseController>(std::move(hooks), [this]() -> std::unique_ptr<SpaceMouseBackend> {
      auto made = std::make_unique<TestBackend>();
      backend = made.get();
      return made;
    });
    controller->refresh();
  }
  // A press and a release `heldMs` later.
  void press(int button, std::int64_t heldMs = 100) {
    if (backend == nullptr) {
      return;
    }
    backend->button(button, true);
    now += heldMs;
    controller->keysDue();
    backend->button(button, false);
    now += 50;
  }
};

// The names of a known device's keys beside their numbers.
void keyNameTests() {
  using namespace mitcad;
  CHECK(spaceMouseKeyName(0x256f, 0xc633, 26) == QStringLiteral("Rotation Toggle"));
  CHECK(spaceMouseKeyName(0x256f, 0xc633, 1) == QStringLiteral("Fit"));
  CHECK(spaceMouseKeyName(0x256f, 0xc633, 0) == QStringLiteral("Menu"));
  CHECK(spaceMouseKeyName(0x256f, 0xc633, 2) == QStringLiteral("T/B"));
  CHECK(spaceMouseKeyName(0x256f, 0xc633, 4) == QStringLiteral("R/L"));
  CHECK(spaceMouseKeyName(0x256f, 0xc633, 5) == QStringLiteral("F/BK"));
  CHECK(spaceMouseKeyName(0x256f, 0xc633, 12) == QStringLiteral("1"));
  CHECK(spaceMouseKeyName(0x256f, 0xc633, 21) == QStringLiteral("10"));
  CHECK(spaceMouseKeyName(0x256f, 0xc633, 24) == QStringLiteral("Shift"));
  // A SpaceMouse Pro: its lock key, its keys 1 to 4 and T, R, F.
  CHECK(spaceMouseKeyName(0x046d, 0xc62b, 26) == QStringLiteral("Rotation Lock"));
  CHECK(spaceMouseKeyName(0x046d, 0xc62b, 15) == QStringLiteral("4"));
  CHECK(spaceMouseKeyName(0x046d, 0xc62b, 16).isEmpty() && spaceMouseKeyName(0x046d, 0xc62b, 3).isEmpty());
  CHECK(spaceMouseKeyName(0x046d, 0xc62b, 2) == QStringLiteral("T"));
  // Other devices, a name without ids, and buttons out of range: none.
  CHECK(spaceMouseKeyName(0x256f, 0xc635, 1).isEmpty());
  CHECK(spaceMouseKeyName(QStringLiteral("/var/run/spnav.sock"), 26).isEmpty());
  CHECK(spaceMouseKeyName(kEnterprise, 26) == QStringLiteral("Rotation Toggle"));
  CHECK(spaceMouseKeyName(kEnterprise, 40).isEmpty() && spaceMouseKeyName(kEnterprise, -1).isEmpty());
}

// A row added from a pressed button: while the tab waits for a press
// (shown in the active window; here the test says so), the press shows
// the button's row, added when missing, and runs nothing; otherwise the
// press runs its command as before. A row added changes no setting; its
// command chosen does. Add Button adds a button chosen from those
// without a row; the pressed buttons come back as rows on a page made
// again; a device's default arriving while the page is open adds its row.
void pressedRowTests() {
  using namespace mitcad;
  SpaceMouseStatus& status = spaceMouseStatus();
  const SpaceMouseStatus before = status;
  status.buttonsPressed = 0;
  status.device = kEnterprise;
  const QtMessageHandler previous = qInstallMessageHandler(catchMessage);
  caught().clear();
  {
    NavigationSettings navigation;
    NavigationPreferences page(navigation, schemes(), nullptr, offered());
    int changes = 0;
    page.changed = [&changes] { ++changes; };
    auto* table = page.findChild<QTableWidget*>(QStringLiteral("navigationSpaceMouseButtons"));
    auto* choice = page.findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseAddChoice"));
    auto* add = page.findChild<QPushButton*>(QStringLiteral("navigationSpaceMouseAdd"));
    CHECK(table != nullptr && choice != nullptr && add != nullptr);
    CHECK((rowsOf(page) == std::vector<int>{0, 1}));
    CHECK(status.captureOwner == &page && !page.takesSpaceMouseButtons()); // not shown: takes nothing
    Device device;
    device.settings = page.chosen().spaceMouse;
    // The page not waiting: a press runs its command.
    device.press(0);
    CHECK(device.ran == QStringList(QStringLiteral("view.fit")));
    CHECK((rowsOf(page) == std::vector<int>{0, 1}));
    // Waiting: the numbered key 1 (button 13) pressed shows its row, by
    // its key's name, and runs nothing.
    status.capturing = [] { return true; };
    device.press(12);
    CHECK(device.ran == QStringList(QStringLiteral("view.fit")));
    CHECK((rowsOf(page) == std::vector<int>{0, 1, 12}));
    CHECK(table != nullptr && table->item(2, 0) != nullptr &&
          table->item(2, 0)->text() == QStringLiteral("Button 13 (1)"));
    CHECK(caught().contains(QStringLiteral("3D mouse: button 13 shown in Preferences")));
    CHECK(caught().contains(QStringLiteral("Preferences: 3D mouse button 13 added (pressed)")));
    CHECK(!caught().contains(QStringLiteral("3D mouse: button 13 has no command")));
    CHECK(changes == 0 && page.chosen().spaceMouse.buttons == SpaceMouseSettings().buttons);
    CHECK(commandOf(page, 12) != nullptr && commandOf(page, 12)->currentIndex() == 0); // None
    // A press of a button with a row shows it; its command does not run.
    device.press(0);
    CHECK(device.ran.size() == 1 && caught().contains(QStringLiteral("Preferences: 3D mouse button 1 shown (pressed)")));
    CHECK((rowsOf(page) == std::vector<int>{0, 1, 12}));
    // Its command chosen: the setting, not None.
    choose(commandOf(page, 12), QStringLiteral("view.iso"));
    CHECK(changes == 1 && page.chosen().spaceMouse.buttons.value(12) == QStringLiteral("view.iso"));
    CHECK(page.chosen().spaceMouse.buttons.size() == 13 && page.chosen().spaceMouse.noneButtons == 0);
    // Add Button: the buttons without a row, by their keys' names.
    if (choice != nullptr && add != nullptr) {
      CHECK(choice->count() == kSpaceMouseButtonCount - 3 && choice->findData(12) < 0);
      const int rotation = choice->findData(26);
      CHECK(rotation >= 0 && choice->itemText(rotation) == QStringLiteral("Button 27 (Rotation Toggle)"));
      choice->setCurrentIndex(rotation);
      add->click();
      CHECK((rowsOf(page) == std::vector<int>{0, 1, 12, 26}) && choice->findData(26) < 0);
      CHECK(caught().contains(QStringLiteral("Preferences: 3D mouse button 27 added")));
      CHECK(changes == 1);
      for (int button = 0; button < kSpaceMouseButtonCount; ++button) {
        page.showSpaceMouseButton(button);
      }
      CHECK(choice->count() == 0 && !choice->isEnabled() && !add->isEnabled());
    }
    // A device's defaults arriving while the page is open: their rows.
    SpaceMouseSettings live = page.chosen().spaceMouse;
    CHECK(addSpaceMouseDeviceButtons(live, kEnterprise));
    page.followSpaceMouse(live);
    CHECK(page.chosen().spaceMouse.buttons == live.buttons);
    CHECK(commandOf(page, 2) != nullptr && commandOf(page, 2)->currentData().toString() == QStringLiteral("view.top"));
    status.capturing = before.capturing;
  }
  // A page made again shows the rows of the buttons pressed (1 and 13),
  // not of a button only added there without a command.
  {
    NavigationSettings navigation;
    NavigationPreferences again(navigation, schemes(), nullptr, offered());
    CHECK((rowsOf(again) == std::vector<int>{0, 1, 12}));
  }
  CHECK(status.captureOwner == nullptr && !status.capture);
  qInstallMessageHandler(previous);
  status = before;
}

// Rotation Toggle on Lock Rotation, Fit on Fit and a numbered key on
// Isometric View in one profile with an Enterprise's QuickView defaults,
// kept through a save and a reload, and each run by its button.
void enterpriseProfileTests() {
  using namespace mitcad;
  SpaceMouseStatus& status = spaceMouseStatus();
  const SpaceMouseStatus before = status;
  status.buttonsPressed = 0;
  const QString lock = spaceMouseLockRotationCommand();
  Device device;
  CHECK(device.backend != nullptr);
  if (device.backend == nullptr) {
    return;
  }
  device.backend->connection(true, kEnterprise);
  CHECK(device.changes == 1 && device.settings.buttons.value(2) == QStringLiteral("view.top"));
  CHECK(device.settings.buttons.value(26) == lock);
  CHECK(status.device == kEnterprise);
  NavigationSettings navigation;
  navigation.spaceMouse = device.settings;
  QStringList chosen;
  {
    NavigationPreferences page(navigation, schemes(), nullptr, offered());
    CHECK((rowsOf(page) == std::vector<int>{0, 1, 2, 3, 4, 5, 6, 7, 26}));
    choose(commandOf(page, 1), QStringLiteral("view.fit")); // the Fit key
    page.showSpaceMouseButton(12);                          // the numbered key 1
    choose(commandOf(page, 12), QStringLiteral("view.iso"));
    CHECK(commandOf(page, 26) != nullptr && commandOf(page, 26)->currentData().toString() == lock);
    device.settings = page.chosen().spaceMouse;
    chosen = device.settings.buttons;
  }
  const QString fit = QStringLiteral("view.fit");
  QStringList expected{fit,
                       fit,
                       QStringLiteral("view.top"),
                       QStringLiteral("view.left"),
                       QStringLiteral("view.right"),
                       QStringLiteral("view.front"),
                       QStringLiteral("view.bottom"),
                       QStringLiteral("view.back")};
  while (expected.size() < 27) {
    expected.append(QString());
  }
  expected[12] = QStringLiteral("view.iso");
  expected[26] = lock;
  CHECK(chosen == expected && device.settings.noneButtons == 0);
  // Saved and read again: the same profile, which the device connecting
  // again leaves as it is.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  {
    QSettings store(directory.filePath(QStringLiteral("profile.ini")), QSettings::IniFormat);
    saveSpaceMouseSettings(store, device.settings);
  }
  SpaceMouseSettings reread;
  {
    QSettings store(directory.filePath(QStringLiteral("profile.ini")), QSettings::IniFormat);
    loadSpaceMouseSettings(store, reread);
    CHECK(store.value(QStringLiteral("view/spaceMouseButtonsNone")).toByteArray() == QByteArray("[]"));
  }
  CHECK(reread.buttons == expected && reread.noneButtons == 0);
  device.settings = reread;
  device.backend->connection(true, kEnterprise);
  CHECK(device.changes == 1 && device.settings.buttons == expected);
  // Each button its own command: Fit, Isometric View, Lock Rotation, and
  // T/B's tap and hold.
  device.ran.clear();
  device.press(1);
  device.press(12);
  device.press(26);
  device.press(2, 100);
  device.press(2, kSpaceMouseHoldMs + 10);
  CHECK((device.ran == QStringList{fit, QStringLiteral("view.iso"), lock, QStringLiteral("view.top"),
                                   QStringLiteral("view.bottom")}));
  status = before;
}

// The padding an earlier SpaceMouse Pro binding left (buttons 3 to 26
// empty up to its lock key's Lock Rotation) does not keep an Enterprise's
// QuickView defaults out, saved before mitcad#2678 or now; a lock key
// left empty in settings saved before it was the user's None and stays.
void paddingTests() {
  using namespace mitcad;
  const QString lock = spaceMouseLockRotationCommand();
  const auto earlier = [&lock](bool lockKeyNone) {
    QJsonArray buttons{QStringLiteral("view.fit"), QStringLiteral("view.home")};
    while (buttons.size() < 26) {
      buttons.append(QString());
    }
    buttons.append(lockKeyNone ? QString() : lock);
    return QJsonDocument(buttons).toJson(QJsonDocument::Compact);
  };
  QTemporaryDir directory;
  CHECK(directory.isValid());
  {
    // Saved before mitcad#2678, with no list of None.
    QSettings store(directory.filePath(QStringLiteral("earlier.ini")), QSettings::IniFormat);
    store.setValue(QStringLiteral("view/spaceMouseButtons"), earlier(false));
    SpaceMouseSettings settings;
    loadSpaceMouseSettings(store, settings);
    CHECK(settings.buttons.size() == 27 && settings.noneButtons == 0 && !spaceMouseButtonAssigned(settings, 2));
    std::vector<int> added;
    CHECK(addSpaceMouseDeviceButtons(settings, kEnterprise, &added));
    CHECK((added == std::vector<int>{2, 3, 4, 5, 6, 7}));
    CHECK(settings.buttons.at(2) == QStringLiteral("view.top") && settings.buttons.at(7) == QStringLiteral("view.back"));
    CHECK(settings.buttons.size() == 27 && settings.buttons.at(26) == lock && settings.buttons.at(8).isEmpty());
    // Its lock key left empty then: None, kept; the views still come.
    store.setValue(QStringLiteral("view/spaceMouseButtons"), earlier(true));
    loadSpaceMouseSettings(store, settings);
    CHECK(spaceMouseButtonSetToNone(settings, 26) && !spaceMouseButtonSetToNone(settings, 2));
    added.clear();
    CHECK(addSpaceMouseDeviceButtons(settings, kEnterprise, &added));
    CHECK((added == std::vector<int>{2, 3, 4, 5, 6, 7}) && settings.buttons.at(26).isEmpty());
  }
  // A Pro's default today, saved and read again: padding, not None.
  {
    SpaceMouseSettings pro;
    CHECK(addSpaceMouseDeviceButtons(pro, kPro) && pro.noneButtons == 0);
    QSettings store(directory.filePath(QStringLiteral("pro.ini")), QSettings::IniFormat);
    saveSpaceMouseSettings(store, pro);
    SpaceMouseSettings reread;
    loadSpaceMouseSettings(store, reread);
    CHECK(reread.buttons == pro.buttons && reread.noneButtons == 0);
    std::vector<int> added;
    CHECK(addSpaceMouseDeviceButtons(reread, kEnterprise, &added));
    CHECK((added == std::vector<int>{2, 3, 4, 5, 6, 7}) && reread.buttons.at(26) == lock);
  }
  // The controller: a Pro's padding in the settings, the Enterprise
  // connecting gets its QuickView keys, and T/B taps Top.
  {
    SpaceMouseStatus& status = spaceMouseStatus();
    const SpaceMouseStatus before = status;
    Device device;
    CHECK(addSpaceMouseDeviceButtons(device.settings, kPro));
    if (device.backend != nullptr) {
      device.backend->connection(true, kEnterprise);
      CHECK(device.changes == 1 && device.settings.buttons.value(2) == QStringLiteral("view.top"));
      device.press(2);
      CHECK(device.ran == QStringList(QStringLiteral("view.top")));
    }
    status = before;
  }
}

// A None the user chose is kept: on a key with a default (T/B), and on a
// padding row chosen as None again; saved, read again, and not filled by
// the device's defaults; a page made again shows their rows.
void explicitNoneTests() {
  using namespace mitcad;
  SpaceMouseStatus& status = spaceMouseStatus();
  const SpaceMouseStatus before = status;
  status.buttonsPressed = 0;
  status.device = kEnterprise;
  SpaceMouseSettings defaults;
  CHECK(addSpaceMouseDeviceButtons(defaults, kEnterprise));
  NavigationSettings navigation;
  navigation.spaceMouse = defaults;
  SpaceMouseSettings chosen;
  {
    NavigationPreferences page(navigation, schemes(), nullptr, offered());
    int changes = 0;
    page.changed = [&changes] { ++changes; };
    choose(commandOf(page, 2), QString()); // T/B: None
    CHECK(changes == 1 && spaceMouseButtonSetToNone(page.chosen().spaceMouse, 2));
    page.showSpaceMouseButton(8); // padding: shows None
    QComboBox* padding = commandOf(page, 8);
    CHECK(padding != nullptr && padding->currentIndex() == 0 && !spaceMouseButtonSetToNone(page.chosen().spaceMouse, 8));
    if (padding != nullptr) {
      emit padding->activated(0); // None chosen again in its list
    }
    CHECK(changes == 2 && spaceMouseButtonSetToNone(page.chosen().spaceMouse, 8));
    // A command chosen again in its list changes nothing more.
    QComboBox* right = commandOf(page, 4);
    if (right != nullptr) {
      emit right->activated(right->currentIndex());
    }
    CHECK(changes == 2);
    chosen = page.chosen().spaceMouse;
  }
  QTemporaryDir directory;
  CHECK(directory.isValid());
  SpaceMouseSettings reread;
  {
    QSettings store(directory.filePath(QStringLiteral("none.ini")), QSettings::IniFormat);
    saveSpaceMouseSettings(store, chosen);
    loadSpaceMouseSettings(store, reread);
    CHECK(store.value(QStringLiteral("view/spaceMouseButtonsNone")).toByteArray() == QByteArray("[3,9]"));
  }
  CHECK(reread.buttons == chosen.buttons && reread.buttons.at(2).isEmpty() && reread.buttons.at(8).isEmpty());
  CHECK(spaceMouseButtonSetToNone(reread, 2) && spaceMouseButtonSetToNone(reread, 8));
  CHECK(!addSpaceMouseDeviceButtons(reread, kEnterprise) && reread.buttons.at(2).isEmpty());
  {
    NavigationSettings again;
    again.spaceMouse = reread;
    NavigationPreferences page(again, schemes(), nullptr, offered());
    const std::vector<int> rows = rowsOf(page);
    CHECK((rows == std::vector<int>{0, 1, 2, 3, 4, 5, 6, 7, 8, 26}));
    CHECK(commandOf(page, 2) != nullptr && commandOf(page, 2)->currentIndex() == 0);
  }
  // A command chosen for it again: no longer None.
  setSpaceMouseButton(reread, 2, QStringLiteral("view.top"));
  CHECK(!spaceMouseButtonSetToNone(reread, 2) && reread.buttons.at(2) == QStringLiteral("view.top"));
  status = before;
}

} // namespace

int spaceMouseButtonsTests() {
  keyNameTests();
  pressedRowTests();
  enterpriseProfileTests();
  paddingTests();
  explicitNoneTests();
  return failures;
}
MITCAD_UNIT_TEST(spaceMouseButtonsTests);
