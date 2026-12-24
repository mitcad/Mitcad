// SPDX-License-Identifier: MIT
// Preferences › Display › Keep messages in the band (mitcad#6253): the
// preference (6 s without a saved choice, each choice saved and read back as
// the next start reads it, an unknown one read as 6 s, the windows told once
// per change, Restore Defaults' 6 s, carried by settings export and import);
// each choice's times by level (MessageLog::lifetime): today's by default,
// 15 s and a warning 25 s, or none; until closed, a hint stays until its ×
// or a newer message, a cleared status line leaves it, and an error, a
// message with a button and the stub keep their rules; and every window's
// messages (MessageCenter) taking a change at once, the message shown in
// full with its new time, and held while the pointer is over its text
// (MessageBand).
#include "UnitTests.hpp"
#include "framework/MessageBand.hpp"
#include "framework/MessageBandTime.hpp"
#include "framework/MessageLog.hpp"
#include "framework/SettingsTransfer.hpp"

#include <cstdio>
#include <cstdlib>
#include <initializer_list>

#include <QCoreApplication>
#include <QDate>
#include <QDateTime>
#include <QEnterEvent>
#include <QEvent>
#include <QObject>
#include <QPointF>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>
#include <QTime>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "message_band_time.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kHint = QStringLiteral("Select a face to sketch on");
const QString kWarning = QStringLiteral("The section could not cut Body1");
const QString kError = QStringLiteral("The radius is too large");

QDateTime at(int second) { return QDateTime(QDate(2026, 12, 23), QTime(12, 0, 0).addSecs(second)); }

// What the settings file holds now, as the next start reads it.
QString savedValue(const QString& key) {
  QSettings settings;
  settings.sync();
  return settings.value(key).toString();
}

void preferenceTests() {
  int told = 0;
  MessageBandTime toldTime = MessageBandTime::Standard;
  const QMetaObject::Connection counting =
      QObject::connect(&MessageBandTimeNotifier::instance(), &MessageBandTimeNotifier::messageBandTimeChanged,
                       [&told, &toldTime](MessageBandTime time) {
                         ++told;
                         toldTime = time;
                       });

  // The default: 6 s, nothing saved.
  CHECK(messageBandTimeKey() == QStringLiteral("view/messageBandTime"));
  CHECK(!QSettings().contains(messageBandTimeKey()));
  CHECK(savedMessageBandTime() == MessageBandTime::Standard);
  CHECK(!saveMessageBandTime(MessageBandTime::Standard)); // no change
  CHECK(told == 0);

  // Each choice saved and read back; the windows told once.
  CHECK(saveMessageBandTime(MessageBandTime::Long));
  CHECK(savedValue(messageBandTimeKey()) == QStringLiteral("15s"));
  CHECK(savedMessageBandTime() == MessageBandTime::Long);
  CHECK(told == 1);
  CHECK(toldTime == MessageBandTime::Long);
  CHECK(!saveMessageBandTime(MessageBandTime::Long));
  CHECK(told == 1);
  CHECK(saveMessageBandTime(MessageBandTime::UntilClosed));
  CHECK(savedValue(messageBandTimeKey()) == QStringLiteral("until-closed"));
  CHECK(savedMessageBandTime() == MessageBandTime::UntilClosed);
  CHECK(told == 2);

  // Restore Defaults.
  CHECK(saveMessageBandTime(MessageBandTime::Standard));
  CHECK(savedValue(messageBandTimeKey()) == QStringLiteral("6s"));
  CHECK(savedMessageBandTime() == MessageBandTime::Standard);
  CHECK(told == 3);
  CHECK(toldTime == MessageBandTime::Standard);

  // A choice this version does not know.
  QSettings().setValue(messageBandTimeKey(), QStringLiteral("a week"));
  CHECK(savedMessageBandTime() == MessageBandTime::Standard);

  // Settings export and import carry it, with the other preferences.
  CHECK(settingsGroupOf(messageBandTimeKey()) == QStringLiteral("preferences"));
  QSettings().remove(messageBandTimeKey());
  QObject::disconnect(counting);
}

void lifetimeTests() {
  for (const NoticeLevel level :
       {NoticeLevel::Hint, NoticeLevel::Progress, NoticeLevel::Information, NoticeLevel::Success}) {
    CHECK(MessageLog::lifetime(level, MessageBandTime::Standard) == 6000);
    CHECK(MessageLog::lifetime(level, MessageBandTime::Long) == 15000);
    CHECK(MessageLog::lifetime(level, MessageBandTime::UntilClosed) == 0);
  }
  CHECK(MessageLog::lifetime(NoticeLevel::Warning, MessageBandTime::Standard) == 10000);
  CHECK(MessageLog::lifetime(NoticeLevel::Warning, MessageBandTime::Long) == 25000);
  CHECK(MessageLog::lifetime(NoticeLevel::Warning, MessageBandTime::UntilClosed) == 0);
  for (const MessageBandTime time : {MessageBandTime::Standard, MessageBandTime::Long, MessageBandTime::UntilClosed}) {
    CHECK(MessageLog::lifetime(NoticeLevel::Error, time) == 0);
    // A message with a button does not fade.
    MessageLog log;
    log.setBandTime(time);
    CHECK(log.fullLifetime() == 0); // nothing shown
    CHECK(log.add(kHint, NoticeLevel::Hint, QString(), at(0), QStringLiteral("Update")));
    CHECK(log.fullLifetime() == 0);
  }

  MessageLog log;
  CHECK(log.bandTime() == MessageBandTime::Standard);
  CHECK(!log.setBandTime(MessageBandTime::Standard)); // no change
  CHECK(log.add(kHint, NoticeLevel::Hint, QString(), at(0)));
  CHECK(log.fullLifetime() == 6000);
  CHECK(log.setBandTime(MessageBandTime::Long));
  CHECK(log.fullLifetime() == 15000);
  CHECK(log.add(kWarning, NoticeLevel::Warning, QString(), at(1)));
  CHECK(log.fullLifetime() == 25000);
}

// Until closed: what still takes a message away, and what does not.
void untilClosedTests() {
  MessageLog log;
  CHECK(log.setBandTime(MessageBandTime::UntilClosed));
  CHECK(log.add(kHint, NoticeLevel::Hint, QString(), at(0)));
  CHECK(log.fullLifetime() == 0);
  // A command that starts and a cleared status line leave it.
  CHECK(!log.commandStarted());
  CHECK(!log.add(QString(), NoticeLevel::Hint, QString(), at(1)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.full()->text == kHint);
  // A newer message of the same level takes its place; the × closes that,
  // without a stub.
  const QString next = QStringLiteral("Select an edge");
  CHECK(log.add(next, NoticeLevel::Hint, QString(), at(2)));
  CHECK(log.full()->text == next);
  CHECK(log.close());
  CHECK(log.shown() == MessageLog::Shown::None);

  // A warning stays over a hint, and leaves its stub when closed.
  CHECK(log.add(kWarning, NoticeLevel::Warning, QString(), at(3)));
  CHECK(!log.add(kHint, NoticeLevel::Hint, QString(), at(4)));
  CHECK(log.full()->text == kWarning);
  // An error takes its place and goes with the next command.
  CHECK(log.add(kError, NoticeLevel::Error, QString(), at(5)));
  CHECK(log.full()->text == kError);
  CHECK(log.commandStarted());
  CHECK(log.shown() == MessageLog::Shown::Stub);

  // By default a cleared status line takes a hint away, as before.
  MessageLog standard;
  CHECK(standard.add(kHint, NoticeLevel::Hint, QString(), at(6)));
  CHECK(!standard.add(QString(), NoticeLevel::Hint, QString(), at(7)));
  CHECK(standard.shown() == MessageLog::Shown::None);
}

// The timer runs for about `milliseconds` (coarse timers are 5 % off).
bool runsFor(const MessageCenter& center, int milliseconds) {
  return std::abs(center.remainingTime() - milliseconds) <= milliseconds / 10;
}

// Two windows' messages: a change reaches both at once, and a window opened
// later starts with it.
void windowTests() {
  MessageCenter first;
  MessageCenter second;
  CHECK(first.log().bandTime() == MessageBandTime::Standard);
  CHECK(first.remainingTime() == -1);
  first.post(kHint, NoticeLevel::Hint);
  second.post(kWarning, NoticeLevel::Warning);
  CHECK(runsFor(first, 6000));
  CHECK(runsFor(second, 10000));

  CHECK(saveMessageBandTime(MessageBandTime::Long));
  CHECK(runsFor(first, 15000));
  CHECK(runsFor(second, 25000));

  CHECK(saveMessageBandTime(MessageBandTime::UntilClosed));
  CHECK(first.remainingTime() == -1);
  CHECK(second.remainingTime() == -1);
  CHECK(first.log().shown() == MessageLog::Shown::Full);
  const MessageCenter later;
  CHECK(later.log().bandTime() == MessageBandTime::UntilClosed);

  // Back: what is shown fades again; an error and a button's message do
  // not.
  CHECK(saveMessageBandTime(MessageBandTime::Standard));
  CHECK(runsFor(first, 6000));
  CHECK(runsFor(second, 10000));
  first.post(kError, NoticeLevel::Error);
  CHECK(first.remainingTime() == -1);
  second.postAction(kWarning, NoticeLevel::Warning, QStringLiteral("Update"), [] {});
  CHECK(second.remainingTime() == -1);
  CHECK(saveMessageBandTime(MessageBandTime::Long));
  CHECK(first.remainingTime() == -1);
  CHECK(second.remainingTime() == -1);
  CHECK(saveMessageBandTime(MessageBandTime::Standard));
  QSettings().remove(messageBandTimeKey());
}

// The pointer over the text of the message shown in full holds it.
void pointerTests() {
  MessageCenter center;
  MessageBand band(center);
  band.resize(600, 60);
  band.show();
  auto* text = band.findChild<QWidget*>(QStringLiteral("messageBandText"));
  CHECK(text != nullptr);
  if (text == nullptr) {
    return;
  }
  const auto enter = [text] {
    QEnterEvent event{QPointF(), QPointF(), QPointF()};
    QCoreApplication::sendEvent(text, &event);
  };
  const auto leave = [text] {
    QEvent event(QEvent::Leave);
    QCoreApplication::sendEvent(text, &event);
  };
  center.post(kHint, NoticeLevel::Hint);
  CHECK(text->isVisible());
  CHECK(runsFor(center, 6000));
  enter();
  CHECK(center.remainingTime() == -1);
  CHECK(center.log().shown() == MessageLog::Shown::Full);
  // A newer message in its place under the pointer is held too, and a
  // changed preference starts no time meanwhile.
  center.post(kWarning, NoticeLevel::Warning);
  CHECK(center.remainingTime() == -1);
  CHECK(saveMessageBandTime(MessageBandTime::Long));
  CHECK(center.remainingTime() == -1);
  // The pointer leaves: its whole time again.
  leave();
  CHECK(runsFor(center, 25000));

  // Closed under the pointer: the next message fades as any other.
  enter();
  CHECK(center.remainingTime() == -1);
  center.close();
  CHECK(!text->isVisible());
  center.post(kHint, NoticeLevel::Hint);
  CHECK(runsFor(center, 15000));

  // An error under the pointer has no time before or after.
  center.post(kError, NoticeLevel::Error);
  enter();
  leave();
  CHECK(center.remainingTime() == -1);
  CHECK(center.log().shown() == MessageLog::Shown::Full);
  CHECK(saveMessageBandTime(MessageBandTime::Standard));
  QSettings().remove(messageBandTimeKey());
}

} // namespace

int messageBandTimeTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("message_band_time"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());

  preferenceTests();
  lifetimeTests();
  untilClosedTests();
  windowTests();
  pointerTests();

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

MITCAD_UNIT_TEST(messageBandTimeTests);
