// SPDX-License-Identifier: MIT
// Preferences › Display › Show hints in the message band (mitcad#4535,
// GitHub mitcad/Mitcad#1486): the preference (on without a saved choice,
// off saved and read back as the next start reads it, the windows told once
// per change, carried by settings export and import), and the band's rules
// with hints kept out (MessageLog::setHintsShown): a sketch drag's hint goes
// to the history only and leaves the band as it was (nothing, the message
// shown in full, the stub of a warning or an error, a band cleared by
// another design); warnings, errors, information, successes, progress, a
// hint with a button and a sketch's notice show as before; a hint shown in
// full when it is turned off stays its time; on again (the default), hints
// show in full as they always did.
#include "UnitTests.hpp"
#include "framework/MessageBandHints.hpp"
#include "framework/MessageLog.hpp"
#include "framework/SettingsTransfer.hpp"

#include <cstdio>
#include <initializer_list>

#include <QCoreApplication>
#include <QDate>
#include <QDateTime>
#include <QJsonArray>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>
#include <QTime>
#include <QVariant>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "message_band_hints.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QDateTime at(int second) { return QDateTime(QDate(2026, 12, 12), QTime(12, 0, 0).addSecs(second)); }

const QString kDragHint = QStringLiteral(
    "Drag: the point snaps to points and curves and is held where it is dropped (Shift or Alt: no snap).");

// What the settings file holds now, as the next start reads it.
QVariant savedValue(const QString& key) {
  QSettings settings;
  settings.sync();
  return settings.value(key);
}

void preferenceTests() {
  int told = 0;
  bool toldShown = true;
  const QMetaObject::Connection counting =
      QObject::connect(&MessageBandHintsNotifier::instance(), &MessageBandHintsNotifier::messageBandHintsChanged,
                       [&told, &toldShown](bool shown) {
                         ++told;
                         toldShown = shown;
                       });

  // The default: on, nothing saved.
  CHECK(messageBandHintsKey() == QStringLiteral("view/messageBandHints"));
  CHECK(!QSettings().contains(messageBandHintsKey()));
  CHECK(savedMessageBandHints());
  CHECK(!saveMessageBandHints(true)); // no change
  CHECK(told == 0);

  // Off: saved (the next start reads it) and read back; the windows told
  // once.
  CHECK(saveMessageBandHints(false));
  CHECK(savedValue(messageBandHintsKey()).toBool() == false);
  CHECK(!savedMessageBandHints());
  CHECK(told == 1);
  CHECK(!toldShown);
  CHECK(!saveMessageBandHints(false));
  CHECK(told == 1);

  // On again (Preferences or Restore Defaults).
  CHECK(saveMessageBandHints(true));
  CHECK(savedValue(messageBandHintsKey()).toBool() == true);
  CHECK(savedMessageBandHints());
  CHECK(told == 2);
  CHECK(toldShown);

  // Settings export and import carry it, with the other preferences.
  CHECK(settingsGroupOf(messageBandHintsKey()) == QStringLiteral("preferences"));
  QSettings().remove(messageBandHintsKey());
  QObject::disconnect(counting);
}

// On (the default): a hint shows in full and fades without a stub, as
// before.
void shownTests() {
  MessageLog log;
  CHECK(log.hintsShown());
  CHECK(!log.setHintsShown(true)); // no change
  CHECK(log.add(kDragHint, NoticeLevel::Hint, QString(), at(0)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.full()->text == kDragHint);
  CHECK(!log.entries().front().quiet);
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::None);
}

// Off: the drag hint in the history only; the band as it was.
void keptOutTests() {
  MessageLog log;
  CHECK(log.setHintsShown(false));
  CHECK(!log.setHintsShown(false));
  CHECK(!log.hintsShown());

  // An empty band stays empty; View › Message History lists the hint.
  CHECK(!log.add(kDragHint, NoticeLevel::Hint, QString(), at(0)));
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.full() == nullptr);
  CHECK(log.stub() == nullptr);
  CHECK(log.banded() == nullptr);
  CHECK(log.size() == 1);
  CHECK(log.latest()->text == kDragHint);
  CHECK(log.latest()->level == NoticeLevel::Hint);
  CHECK(log.latest()->quiet);
  CHECK(log.latest()->number == 1);
  // The same hint again (the next drag): one entry, counted, still quiet.
  CHECK(!log.add(kDragHint, NoticeLevel::Hint, QString(), at(1)));
  CHECK(log.size() == 1);
  CHECK(log.latest()->count == 2);
  CHECK(log.latest()->quiet);
  CHECK(log.shown() == MessageLog::Shown::None);

  // A warning still shows in full, and the drag hint does not take its
  // place; faded, its stub stays the band's.
  const QString overhangs = QStringLiteral("Overhangs");
  CHECK(log.add(overhangs, NoticeLevel::Warning, QString(), at(2)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(!log.add(kDragHint, NoticeLevel::Hint, QString(), at(3)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.full()->text == overhangs);
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.stub()->text == overhangs);
  CHECK(!log.add(kDragHint, NoticeLevel::Hint, QString(), at(4)));
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.stub()->text == overhangs);
  CHECK(log.banded()->text == overhangs);
  CHECK(log.latest()->text == kDragHint); // the history's newest

  // An error still shows in full and stays; the hint goes to the history.
  const QString failed = QStringLiteral("Fillet2: the radius is too large");
  CHECK(log.add(failed, NoticeLevel::Error, QStringLiteral("F4"), at(5), QString(), QString(),
                QStringLiteral("feature/F4")));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(!log.add(kDragHint, NoticeLevel::Hint, QString(), at(6)));
  CHECK(log.full()->text == failed);
  CHECK(log.close());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(!log.add(kDragHint, NoticeLevel::Hint, QString(), at(7)));
  CHECK(log.stub()->text == failed);
  CHECK(log.shownError(QStringLiteral("feature")) != nullptr);
  CHECK(log.shownError(QStringLiteral("feature"))->text == failed);
  // Put right: no stub of the error, nor of the quiet hint.
  CHECK(log.resolve(QStringLiteral("feature/F4")));
  CHECK(log.shown() == MessageLog::Shown::None);

  // Information, a success and progress show in full as before.
  for (const NoticeLevel level : {NoticeLevel::Information, NoticeLevel::Success, NoticeLevel::Progress}) {
    CHECK(log.add(QStringLiteral("Message %1").arg(static_cast<int>(level)), level, QString(), at(8)));
    CHECK(log.shown() == MessageLog::Shown::Full);
    CHECK(!log.latest()->quiet);
    CHECK(log.expire());
  }
  // A hint with a button shows in full and keeps its stub.
  CHECK(log.add(QStringLiteral("part.mitcad changed"), NoticeLevel::Hint, QString(), at(9),
                QStringLiteral("Update")));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.close());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  // A sketch's notice at the Hint level (and the prompt it leads) shows in
  // full.
  const QString pasted = QStringLiteral("The copy is dimensioned to the origin in X and Y: pasted where it was.");
  CHECK(log.add(pasted, NoticeLevel::Hint, QString(), at(10), QString(), QString(), QString(), QJsonArray(),
                MessageDetails(), true));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.full()->text == pasted);
  CHECK(!log.latest()->quiet);
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::None);

  // Another design cleared the band (mitcad#1174): a hint kept out does
  // not bring the stub back.
  CHECK(log.add(overhangs, NoticeLevel::Warning, QString(), at(11)));
  CHECK(log.expire());
  CHECK(log.clear());
  CHECK(!log.add(kDragHint, NoticeLevel::Hint, QString(), at(12)));
  CHECK(log.shown() == MessageLog::Shown::None);
}

// Turned off while a hint shows in full: it stays its time; a hint the band
// showed before, repeated, does not bring back an older stub.
void switchTests() {
  MessageLog log;
  CHECK(log.add(QStringLiteral("Overhangs"), NoticeLevel::Warning, QString(), at(0)));
  CHECK(log.expire());
  CHECK(log.add(kDragHint, NoticeLevel::Hint, QString(), at(1)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.setHintsShown(false));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.full()->text == kDragHint);
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(!log.add(kDragHint, NoticeLevel::Hint, QString(), at(2)));
  CHECK(log.latest()->count == 2);
  CHECK(!log.latest()->quiet); // shown once
  CHECK(log.shown() == MessageLog::Shown::None);

  // On again: hints show in full as before; a quiet entry repeated shows.
  CHECK(!log.add(QStringLiteral("Select a face"), NoticeLevel::Hint, QString(), at(3)));
  CHECK(log.latest()->quiet);
  CHECK(log.setHintsShown(true));
  CHECK(log.add(QStringLiteral("Select a face"), NoticeLevel::Hint, QString(), at(4)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.latest()->count == 2);
  CHECK(!log.latest()->quiet);
}

} // namespace

int messageBandHintsTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("message_band_hints"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());

  preferenceTests();
  shownTests();
  keptOutTests();
  switchTests();

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

MITCAD_UNIT_TEST(messageBandHintsTests);
