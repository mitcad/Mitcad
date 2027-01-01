// SPDX-License-Identifier: MIT
// Check for Updates… on the Updates page of Preferences (mitcad#3838): the
// page's button asks the application's manual check (the controller's part
// is played by the test) with the start-up check off too, on the channel
// the page shows, a channel changed and not accepted included, and saves
// nothing by it (Cancel leaves the saved settings as they were); the page's
// notice shows the application's update row as the windows' bars do (a
// check under way at once, its progress, an offer whose Install acts as the
// bars' does, the result) and goes with the page; with checks turned off
// by the administrator the page says why. Qt Widgets on the offscreen
// platform.
//
// The saved settings and the administrator's switch are the test's own
// (UpdateSettings.cpp needs the application's version and keys): no other
// test of test_app may add update/UpdateSettings.cpp.
#include "UnitTests.hpp"
#include "framework/PreferencesRowLayout.hpp"
#include "update/UpdateNotice.hpp"
#include "update/UpdatePreferences.hpp"
#include "update/UpdateRow.hpp"
#include "update/UpdateSettings.hpp"

#include <cstdio>
#include <memory>

#include <QCheckBox>
#include <QComboBox>
#include <QLabel>
#include <QList>
#include <QObject>
#include <QPushButton>
#include <QString>

namespace mitcad {
namespace {

UpdateSettings savedSettings;
int saves = 0;
bool disabledByAdministrator = false;

} // namespace

UpdateSettings UpdateSettings::load() { return savedSettings; }

void UpdateSettings::save() const {
  savedSettings = *this;
  ++saves;
}

bool updatesDisabledByAdministrator() { return disabledByAdministrator; }

} // namespace mitcad

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "update_preferences.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::UpdateNotice;
using mitcad::UpdatePreferencesBox;
using mitcad::UpdateRow;
using mitcad::UpdateSettings;

QPushButton* checkButton(UpdatePreferencesBox& box) {
  return box.findChild<QPushButton*>(QStringLiteral("updatesCheckNow"));
}

UpdateNotice* noticeOf(UpdatePreferencesBox& box) {
  return box.findChild<UpdateNotice*>(QStringLiteral("updatePreferencesNotice"));
}

bool noticeButtonShown(UpdateNotice* notice, const char* name) {
  const QPushButton* button = notice != nullptr ? notice->findChild<QPushButton*>(QLatin1String(name)) : nullptr;
  return button != nullptr && !button->isHidden();
}

bool hasLabel(UpdatePreferencesBox& box, const QString& text) {
  for (const QLabel* label : box.findChildren<QLabel*>()) {
    if (label->text() == text) {
      return true;
    }
  }
  return false;
}

const QString kChecking = QStringLiteral("Checking for updates…");
const QString kDisabled = QStringLiteral("Update checks are turned off by your administrator.");

} // namespace

int updatePreferencesTests() {
  // Saved: the start-up check off, the releases' channel.
  mitcad::savedSettings = UpdateSettings();
  mitcad::savedSettings.automatic = false;
  mitcad::savedSettings.channel = UpdateSettings::Channel::Stable;
  mitcad::saves = 0;
  mitcad::disabledByAdministrator = false;

  UpdateRow row;
  int installs = 0;
  QObject::connect(&row, &UpdateRow::installClicked, &row, [&installs] { ++installs; });
  QObject::connect(&row, &UpdateRow::closed, &row, [&row] { row.hide(); });
  // The controller's part: a manual check shows its progress in the row.
  QList<UpdateSettings::Channel> asked;
  const auto checkNow = [&row, &asked](UpdateSettings::Channel channel) {
    asked.append(channel);
    row.showProgress(kChecking, 0, 0);
  };

  {
    auto box = std::make_unique<UpdatePreferencesBox>(checkNow, &row);
    QPushButton* button = checkButton(*box);
    CHECK(button != nullptr);
    UpdateNotice* notice = noticeOf(*box);
    CHECK(notice != nullptr);
    if (button == nullptr || notice == nullptr) {
      return failures;
    }
    // As the Preferences dialog does with its pages.
    mitcad::reflowPreferencesPage(box.get());
    // The existing Help action's caption, a secondary button: Return keeps
    // pressing the dialog's OK.
    CHECK(button->text() == QStringLiteral("Check for Updates…"));
    CHECK(button->isEnabled() && !button->isHidden());
    CHECK(!button->autoDefault() && !button->isDefault());
    // Nothing to show yet.
    CHECK(notice->isHidden());

    // With the start-up check off: the check is made, on the saved channel.
    button->click();
    CHECK(asked.size() == 1 && asked.value(0) == UpdateSettings::Channel::Stable);
    CHECK(!notice->isHidden());
    CHECK(notice->text() == kChecking);
    CHECK(noticeButtonShown(notice, "updateNoticeCancel"));

    // The channel changed on the page, not accepted: this check asks on it.
    auto* channel = box->findChild<QComboBox*>();
    CHECK(channel != nullptr);
    if (channel != nullptr) {
      channel->setCurrentIndex(channel->findData(static_cast<int>(UpdateSettings::Channel::Prerelease)));
    }
    CHECK(box->shownChannel() == UpdateSettings::Channel::Prerelease);
    button->click();
    CHECK(asked.size() == 2 && asked.value(1) == UpdateSettings::Channel::Prerelease);
    // Nothing saved by the checks.
    CHECK(mitcad::saves == 0);
    CHECK(UpdateSettings::load().channel == UpdateSettings::Channel::Stable);
    // What OK would save: the page's choices.
    CHECK(box->chosen().channel == UpdateSettings::Channel::Prerelease);
    CHECK(!box->chosen().automatic);

    // An offer: Install on the page acts as the bars' Install does.
    row.showOffer(QStringLiteral("<b>MitCad 1.2.0</b> is available (this is 1.1.0)."), true, true,
                  {{QStringLiteral("sign-in"), QStringLiteral("Sign In…"), QString()}});
    CHECK(notice->text() == QStringLiteral("MitCad 1.2.0 is available (this is 1.1.0)."));
    CHECK(noticeButtonShown(notice, "updateNoticeInstall"));
    CHECK(noticeButtonShown(notice, "updateNoticeReleaseNotes"));
    CHECK(noticeButtonShown(notice, "updateNoticeAction-sign-in"));
    auto* install = notice->findChild<QPushButton*>(QStringLiteral("updateNoticeInstall"));
    if (install != nullptr) {
      install->click();
    }
    CHECK(installs == 1);

    // The result of a check: up to date, with Close, which hides the row.
    row.showMessage(QStringLiteral("MitCad 1.1.0 is up to date."), mitcad::NoticeLevel::Success);
    CHECK(notice->text() == QStringLiteral("MitCad 1.1.0 is up to date."));
    CHECK(!notice->isHidden());
    auto* close = notice->findChild<QPushButton*>(QStringLiteral("updateNoticeClose"));
    CHECK(close != nullptr && !close->isHidden());
    if (close != nullptr) {
      close->click();
    }
    CHECK(!row.shown());
    CHECK(notice->isHidden());
    // Cancel: the page goes, nothing was saved.
  }
  CHECK(mitcad::saves == 0);
  CHECK(UpdateSettings::load().channel == UpdateSettings::Channel::Stable);
  // The row goes on without the page; it is no window.
  row.showProgress(kChecking, 0, 0);
  CHECK(row.windowCount() == 0);

  // Preferences opened while a check is under way: the page shows it at
  // once.
  {
    UpdatePreferencesBox box(checkNow, &row);
    UpdateNotice* notice = noticeOf(box);
    CHECK(notice != nullptr && !notice->isHidden());
    CHECK(notice != nullptr && notice->text() == kChecking);
  }

  // Turned off by the administrator: the page says why, the settings are
  // disabled.
  mitcad::disabledByAdministrator = true;
  {
    UpdatePreferencesBox box(checkNow, &row);
    CHECK(hasLabel(box, kDisabled));
    auto* automatic = box.findChild<QCheckBox*>();
    CHECK(automatic != nullptr && !automatic->isEnabled() && !automatic->isChecked());
    auto* channel = box.findChild<QComboBox*>();
    CHECK(channel != nullptr && !channel->isEnabled());
  }
  mitcad::disabledByAdministrator = false;

  // Without the application's check (no host): no button, no notice.
  {
    UpdatePreferencesBox box;
    CHECK(checkButton(box) == nullptr);
    CHECK(noticeOf(box) == nullptr);
  }
  return failures;
}
MITCAD_UNIT_TEST(updatePreferencesTests);
