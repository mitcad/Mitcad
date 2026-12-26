// SPDX-License-Identifier: MIT
// How long a design has been open and worked on (mitcad#6378, GitHub
// mitcad/Mitcad#1894): the count (files/WorkTime.hpp) on a clock of the
// test's, first in the ticket's case, then in a background tab, across the
// Start page and with another idle time; what is activity in a design's
// window (files/DesignActivity.hpp); Idle after in the settings; and the
// rows of Design Properties. The windows' side runs in
// tools/ui-work-time-test.sh.
#include "UnitTests.hpp"
#include "browser/DesignPropertiesDialog.hpp"
#include "files/DesignActivity.hpp"
#include "files/WorkTime.hpp"
#include "framework/AppSettings.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QDialog>
#include <QEvent>
#include <QJsonObject>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QMainWindow>
#include <QMouseEvent>
#include <QSettings>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "work_time.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

constexpr qint64 kSecond = 1000;
constexpr qint64 kMinute = 60 * kSecond;

// Something done every 10 s in [from, to].
void work(WorkTime& time, qint64 from, qint64 to) {
  for (qint64 now = from; now <= to; now += 10 * kSecond) {
    time.activity(now);
  }
}

void reportedCase() {
  // Idle after 1 minute; worked on for 3 minutes, left alone for 5, worked
  // on for 2: 10 minutes open, 5 active.
  WorkTime time;
  time.setIdleAfter(kMinute);
  const qint64 start = 7 * kMinute;
  time.begin(start, true);
  work(time, start, start + 3 * kMinute);
  // Within the idle time the wait still counts; at it, it is taken back.
  CHECK(time.activeTime(start + 3 * kMinute + 30 * kSecond) == 3 * kMinute + 30 * kSecond);
  CHECK(time.settledActiveTime() == 3 * kMinute);
  CHECK(!time.isIdle(start + 3 * kMinute + 59 * kSecond));
  CHECK(time.isIdle(start + 4 * kMinute));
  CHECK(time.activeTime(start + 4 * kMinute) == 3 * kMinute);
  CHECK(time.activeTime(start + 8 * kMinute) == 3 * kMinute);
  work(time, start + 8 * kMinute, start + 10 * kMinute);
  CHECK(time.activeTime(start + 10 * kMinute) == 5 * kMinute);
  CHECK(time.openTime(start + 10 * kMinute) == 10 * kMinute);
}

void backgroundTab() {
  // A design opened in the active tab, then another design's tab shown:
  // open time only until something is done in it again.
  WorkTime time;
  time.begin(0, true);
  work(time, 0, kMinute);
  time.pause(kMinute + 5 * kSecond);
  CHECK(time.activeTime(4 * kMinute) == kMinute + 5 * kSecond);
  CHECK(time.openTime(4 * kMinute) == 4 * kMinute);
  // Paused again changes nothing.
  time.pause(4 * kMinute);
  CHECK(time.activeTime(4 * kMinute) == kMinute + 5 * kSecond);
  time.activity(5 * kMinute);
  time.activity(6 * kMinute);
  CHECK(time.activeTime(6 * kMinute) == 2 * kMinute + 5 * kSecond);
  // Left while idle: the wait is not counted.
  time.pause(60 * kMinute);
  CHECK(time.activeTime(60 * kMinute) == 2 * kMinute + 5 * kSecond);

  // One opened in the background from the start.
  WorkTime behind;
  behind.begin(0, false);
  CHECK(behind.activeTime(3 * kMinute) == 0);
  CHECK(behind.openTime(3 * kMinute) == 3 * kMinute);
}

void withoutDesign() {
  // Under the Start page nothing is counted; the next design starts at 0.
  WorkTime time;
  time.begin(0, true);
  time.activity(kMinute);
  time.end();
  time.activity(2 * kMinute);
  CHECK(!time.isOpen());
  CHECK(time.openTime(3 * kMinute) == 0);
  CHECK(time.activeTime(3 * kMinute) == 0);
  time.begin(4 * kMinute, true);
  time.activity(5 * kMinute);
  CHECK(time.openTime(5 * kMinute) == kMinute);
  CHECK(time.activeTime(5 * kMinute) == kMinute);
  // The computer's clock set back: nothing is taken off.
  time.activity(3 * kMinute);
  CHECK(time.activeTime(3 * kMinute) == kMinute);
  CHECK(time.openTime(3 * kMinute) == 0);
}

void idleSetting() {
  const QString key = QStringLiteral("documents/idleMinutes");
  // save() writes every General setting: those not there before go again.
  const QStringList kept = QSettings().allKeys();
  QSettings().remove(key);
  CHECK(GeneralSettings::load().idleMinutes == 10);
  CHECK(GeneralSettings::load().idleMilliseconds() == 10 * kMinute);
  GeneralSettings general = GeneralSettings::load();
  general.idleMinutes = 25;
  general.save();
  CHECK(QSettings().value(key).toInt() == 25);
  CHECK(GeneralSettings::load().idleMinutes == 25);
  // An edited settings file: within 1 to 120 minutes.
  QSettings().setValue(key, 0);
  CHECK(GeneralSettings::load().idleMinutes == 1);
  QSettings().setValue(key, 5000);
  CHECK(GeneralSettings::load().idleMinutes == 120);
  // Restore Defaults.
  GeneralSettings{}.save();
  CHECK(GeneralSettings::load().idleMinutes == 10);
  QSettings settings;
  for (const QString& written : settings.allKeys()) {
    if (!kept.contains(written)) {
      settings.remove(written);
    }
  }
}

void press(QWidget* widget) {
  const QPointF at(2, 2);
  QMouseEvent event(QEvent::MouseButtonPress, at, widget->mapToGlobal(at), Qt::LeftButton, Qt::LeftButton,
                    Qt::NoModifier);
  QCoreApplication::sendEvent(widget, &event);
}

void type(QWidget* widget) {
  QKeyEvent event(QEvent::KeyPress, Qt::Key_1, Qt::NoModifier, QStringLiteral("1"));
  QCoreApplication::sendEvent(widget, &event);
}

void activitySources() {
  QMainWindow first;
  QMainWindow second;
  auto* field = new QLineEdit;
  first.setCentralWidget(field);
  auto* other = new QLineEdit;
  second.setCentralWidget(other);
  QDialog dialog(&first); // a dialog of the first design's
  auto* inDialog = new QLineEdit(&dialog);
  QWidget frame; // no design's: a document frame's tab bar
  bool firstActive = true;
  DesignActivity one(&first, [&firstActive] { return firstActive; }, nullptr);
  DesignActivity two(&second, [&firstActive] { return !firstActive; }, nullptr);
  int inputs = 0;
  int otherInputs = 0;
  int works = 0;
  QObject::connect(&one, &DesignActivity::input, &one, [&inputs] { ++inputs; });
  QObject::connect(&two, &DesignActivity::input, &two, [&otherInputs] { ++otherInputs; });
  QObject::connect(&one, &DesignActivity::worked, &one, [&works] { ++works; });
  // Whether `act` counted for the first and for the second design.
  const auto counted = [&inputs, &otherInputs](auto act, bool forFirst, bool forSecond) {
    inputs = 0;
    otherInputs = 0;
    act();
    return (inputs > 0) == forFirst && (otherInputs > 0) == forSecond;
  };
  CHECK(counted([&] { type(field); }, true, false));
  CHECK(counted([&] { press(field); }, true, false));
  CHECK(counted([&] { type(inDialog); }, true, false));
  CHECK(counted([&] { press(&dialog); }, true, false));
  CHECK(counted([&] { press(other); }, false, true));
  // A window of no design: the active design's.
  CHECK(counted([&] { press(&frame); }, true, false));
  firstActive = false;
  CHECK(counted([&] { press(&frame); }, false, true));
  // A key a shortcut takes.
  CHECK(counted(
      [&] {
        QKeyEvent event(QEvent::ShortcutOverride, Qt::Key_S, Qt::ControlModifier);
        QCoreApplication::sendEvent(field, &event);
      },
      true, false));
  // Moving the mouse, entering a widget and letting a key go are none.
  CHECK(counted(
      [&] {
        const QPointF at(3, 3);
        QMouseEvent move(QEvent::MouseMove, at, field->mapToGlobal(at), Qt::NoButton, Qt::NoButton, Qt::NoModifier);
        QCoreApplication::sendEvent(field, &move);
        QEvent leave(QEvent::Leave);
        QCoreApplication::sendEvent(field, &leave);
        QKeyEvent release(QEvent::KeyRelease, Qt::Key_1, Qt::NoModifier);
        QCoreApplication::sendEvent(field, &release);
      },
      false, false));
  // Keys and clicks are no `worked`, which the edit lock counts.
  CHECK(works == 0);
  one.work();
  CHECK(works == 1);
}

void viewRests() {
  // The view rests with its camera moved: work. At rest again with the
  // camera where it was (a message over the view faded), or moved by the
  // view's new size: only the edit lock's.
  QMainWindow window;
  DesignActivity activity(&window, [] { return true; }, nullptr);
  int works = 0;
  int settled = 0;
  QObject::connect(&activity, &DesignActivity::worked, &activity, [&works] { ++works; });
  QObject::connect(&activity, &DesignActivity::viewSettled, &activity, [&settled] { ++settled; });
  activity.viewRested(3, false);
  CHECK(works == 1 && settled == 0);
  activity.viewRested(3, false);
  CHECK(works == 1 && settled == 1);
  activity.viewRested(4, true);
  CHECK(works == 1 && settled == 2);
  // The size's change stays the last one's cause: nothing new.
  activity.viewRested(4, false);
  CHECK(works == 1 && settled == 3);
  activity.viewRested(9, false);
  CHECK(works == 2 && settled == 3);
}

void statisticsRows() {
  CHECK(DesignPropertiesDialog::durationText(0) == QStringLiteral("0 min"));
  CHECK(DesignPropertiesDialog::durationText(59) == QStringLiteral("0 min"));
  CHECK(DesignPropertiesDialog::durationText(5 * 60 + 59) == QStringLiteral("5 min"));
  CHECK(DesignPropertiesDialog::durationText(2 * 3600 + 5 * 60) == QStringLiteral("2 h 5 min"));
  const auto shown = [](const QJsonObject& answer, const DesignTimes& session, const char* row) {
    const DesignPropertiesDialog dialog([&answer](const QJsonObject&) { return answer; }, session);
    const auto* label = dialog.findChild<QLabel*>(QLatin1String(row));
    return label != nullptr ? label->text() : QString();
  };
  // The file's totals hold 5 minutes of this session's 10: 5 more come.
  const QJsonObject answer{
      {QStringLiteral("statistics"),
       QJsonObject{{QStringLiteral("open_seconds"), 7200}, {QStringLiteral("active_seconds"), 3600}}},
      {QStringLiteral("session_counted"),
       QJsonObject{{QStringLiteral("open_seconds"), 300}, {QStringLiteral("active_seconds"), 120}}}};
  const DesignTimes session{600, 300};
  CHECK(shown(answer, session, "designProperties_openTime") ==
        QStringLiteral("10 min this session, 2 h 5 min in total"));
  CHECK(shown(answer, session, "designProperties_activeTime") ==
        QStringLiteral("5 min this session, 1 h 3 min in total"));
  // A design saved before the times were counted: the session alone.
  CHECK(shown(QJsonObject{}, session, "designProperties_openTime") ==
        QStringLiteral("10 min this session, 10 min in total"));
}

} // namespace

int workTimeTests() {
  reportedCase();
  backgroundTab();
  withoutDesign();
  idleSetting();
  activitySources();
  viewRests();
  statisticsRows();
  return failures;
}
MITCAD_UNIT_TEST(workTimeTests);
