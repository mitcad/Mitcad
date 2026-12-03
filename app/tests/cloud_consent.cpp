// SPDX-License-Identifier: MIT
// MitCad Cloud off until turned on (mitcad#2322): off by default; the
// test hook MITCAD_TEST_CLOUD_ENABLED turns it on (1) or off (0) for a run
// without the preference; turning it on records the terms' version and
// the date, turning it off keeps them; the migration turns it on only when
// the preference was never written and a sign-in (or the app's own key)
// is kept, and only once; the terms' pages are the service's; the cloud
// commands offered off, with the app's own identity and with an account
// (mitcad#2334). Available (mitcad#2988): by default (mitcad#3094); the
// preference cloud/available=false hides it, MITCAD_CLOUD_AVAILABLE (1, 0)
// decides for a run, the test hook has it available; not available, it is
// never on and no command is offered, Turn on MitCad Cloud… neither.
#include "UnitTests.hpp"
#include "cloud/CloudConsent.hpp"

#include <cstdio>

#include <QByteArray>
#include <QDate>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cloud_consent.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const char* const kHook = "MITCAD_TEST_CLOUD_ENABLED";
const char* const kAvailableVariable = "MITCAD_CLOUD_AVAILABLE";
const QString kAvailable = QStringLiteral("cloud/available");

// An environment variable as the run had it, put back at the end.
struct EnvKept {
  explicit EnvKept(const char* name) : name(name), was(qEnvironmentVariableIsSet(name)), value(qgetenv(name)) {}
  ~EnvKept() {
    if (was) {
      qputenv(name, value);
    } else {
      qunsetenv(name);
    }
  }
  EnvKept(const EnvKept&) = delete;
  EnvKept& operator=(const EnvKept&) = delete;
  const char* name;
  bool was;
  QByteArray value;
};

// Settings where MitCad Cloud is available (the preference), with neither
// variable set: the tests of the consent itself.
void makeAvailable(QSettings& settings) {
  qunsetenv(kAvailableVariable);
  settings.setValue(kAvailable, true);
}

void defaultsAndHook(const QString& folder) {
  using namespace mitcad;
  QSettings settings(folder + QStringLiteral("/hook.ini"), QSettings::IniFormat);
  qunsetenv(kHook);
  makeAvailable(settings);
  CHECK(!cloudEnabledIn(settings));
  CHECK(!cloudEnabledWritten(settings));
  qputenv(kHook, "1");
  CHECK(cloudEnabledIn(settings));
  CHECK(!cloudEnabledWritten(settings)); // the hook writes nothing
  setCloudEnabledIn(settings, false, QDate(2026, 11, 23));
  CHECK(cloudEnabledIn(settings)); // the hook wins over the preference
  qputenv(kHook, "0");
  setCloudEnabledIn(settings, true, QDate(2026, 11, 23));
  CHECK(!cloudEnabledIn(settings));
  qunsetenv(kHook);
  CHECK(cloudEnabledIn(settings));
  // Anything else than 1 or 0 leaves it to the preference.
  qputenv(kHook, "yes");
  CHECK(cloudEnabledIn(settings));
  qunsetenv(kHook);
}

void acceptance(const QString& folder) {
  using namespace mitcad;
  qunsetenv(kHook);
  QSettings settings(folder + QStringLiteral("/terms.ini"), QSettings::IniFormat);
  makeAvailable(settings);
  setCloudEnabledIn(settings, true, QDate(2026, 11, 23));
  CHECK(cloudEnabledIn(settings));
  CHECK(cloudEnabledWritten(settings));
  CHECK(settings.value(QStringLiteral("cloud/termsVersion")).toString() == QLatin1String(kCloudTermsVersion));
  CHECK(settings.value(QStringLiteral("cloud/termsAccepted")).toString() == QLatin1String("2026-11-23"));
  // Off keeps when they were accepted; on again records the new date.
  setCloudEnabledIn(settings, false, QDate(2026, 12, 1));
  CHECK(!cloudEnabledIn(settings));
  CHECK(settings.value(QStringLiteral("cloud/termsAccepted")).toString() == QLatin1String("2026-11-23"));
  setCloudEnabledIn(settings, true, QDate(2026, 12, 2));
  CHECK(settings.value(QStringLiteral("cloud/termsAccepted")).toString() == QLatin1String("2026-12-02"));
  // The service's own pages.
  CHECK(cloudTermsUrl(QStringLiteral("https://cloud.mitcad.org")) == QLatin1String("https://cloud.mitcad.org/terms"));
  CHECK(cloudPrivacyUrl(QStringLiteral("https://cloud.mitcad.org")) ==
        QLatin1String("https://cloud.mitcad.org/privacy"));
}

void migration(const QString& folder) {
  using namespace mitcad;
  qunsetenv(kHook);
  const QDate today(2026, 11, 23);
  {
    // Nothing kept: stays off and unwritten.
    QSettings settings(folder + QStringLiteral("/fresh.ini"), QSettings::IniFormat);
    makeAvailable(settings);
    CHECK(!migrateCloudEnabled(settings, false, today));
    CHECK(!cloudEnabledIn(settings));
    CHECK(!cloudEnabledWritten(settings));
  }
  {
    // A sign-in kept by an earlier version: on, with the terms recorded;
    // never twice.
    QSettings settings(folder + QStringLiteral("/kept.ini"), QSettings::IniFormat);
    makeAvailable(settings);
    CHECK(migrateCloudEnabled(settings, true, today));
    CHECK(cloudEnabledIn(settings));
    CHECK(settings.value(QStringLiteral("cloud/termsAccepted")).toString() == QLatin1String("2026-11-23"));
    CHECK(!migrateCloudEnabled(settings, true, today));
    // Turned off afterwards: the migration does not turn it on again.
    setCloudEnabledIn(settings, false, today);
    CHECK(!migrateCloudEnabled(settings, true, today));
    CHECK(!cloudEnabledIn(settings));
  }
  {
    // Written off once (the keychain answered that nothing is kept): a
    // sign-in made later by other means does not migrate.
    QSettings settings(folder + QStringLiteral("/off.ini"), QSettings::IniFormat);
    makeAvailable(settings);
    setCloudEnabledIn(settings, false, today);
    CHECK(cloudEnabledWritten(settings));
    CHECK(!migrateCloudEnabled(settings, true, today));
    CHECK(!cloudEnabledIn(settings));
  }
}

// The commands the window offers (mitcad#2334): off, only Turn On; on with
// the app's own identity (no account signed in), Sign In and Sign Out; on
// with an account, Sign Out and no Sign In.
void commandsOffered() {
  using namespace mitcad;
  const QString turnOn = QStringLiteral("cloud.turn_on");
  const QString signIn = QStringLiteral("cloud.sign_in");
  const QString signOut = QStringLiteral("cloud.sign_out");
  const QString open = QStringLiteral("cloud.open");
  // Off (signed in or not: off signs out).
  for (const bool signedIn : {false, true}) {
    CHECK(cloudCommandOffered(turnOn, true, false, signedIn));
    CHECK(!cloudCommandOffered(signIn, true, false, signedIn));
    CHECK(!cloudCommandOffered(signOut, true, false, signedIn));
    CHECK(!cloudCommandOffered(open, true, false, signedIn));
  }
  // On, the app's own identity.
  CHECK(!cloudCommandOffered(turnOn, true, true, false));
  CHECK(cloudCommandOffered(signIn, true, true, false));
  CHECK(cloudCommandOffered(signOut, true, true, false));
  CHECK(cloudCommandOffered(open, true, true, false));
  // On, an account.
  CHECK(!cloudCommandOffered(turnOn, true, true, true));
  CHECK(!cloudCommandOffered(signIn, true, true, true));
  CHECK(cloudCommandOffered(signOut, true, true, true));
  CHECK(cloudCommandOffered(open, true, true, true));
  // Publish Design is always offered: while off it turns MitCad Cloud on
  // first (owner 27.11.2026).
  const QString publish = QStringLiteral("cloud.publish_design");
  for (const bool on : {false, true}) {
    for (const bool signedIn : {false, true}) {
      CHECK(cloudCommandOffered(publish, true, on, signedIn));
    }
  }
  // Not available (mitcad#2988): none, in any state, Turn On and Publish
  // Design neither.
  for (const QString& id : {turnOn, signIn, signOut, open, publish, QStringLiteral("cloud.insert_community")}) {
    for (const bool on : {false, true}) {
      for (const bool signedIn : {false, true}) {
        CHECK(!cloudCommandOffered(id, false, on, signedIn));
      }
    }
  }
}

// MitCad Cloud available by default (mitcad#3094; hideable since
// mitcad#2988): a fresh preference file has it available but not on (the
// person's consent unchanged); the preference cloud/available=false hides
// it whatever cloud/enabled says; the variable MITCAD_CLOUD_AVAILABLE (1
// on, 0 off, over the preference) decides for a run, and the test hook of
// the cloud's UI tests has it available over the preference.
void availability(const QString& folder) {
  using namespace mitcad;
  qunsetenv(kHook);
  qunsetenv(kAvailableVariable);
  QSettings settings(folder + QStringLiteral("/available.ini"), QSettings::IniFormat);
  // A fresh preference file: available, but off until turned on.
  CHECK(cloudAvailableIn(settings));
  CHECK(!cloudEnabledIn(settings));
  CHECK(!cloudEnabledWritten(settings));
  CHECK(cloudCommandOffered(QStringLiteral("cloud.turn_on"), cloudAvailableIn(settings), cloudEnabledIn(settings),
                            false));
  CHECK(!cloudCommandOffered(QStringLiteral("cloud.sign_in"), cloudAvailableIn(settings), cloudEnabledIn(settings),
                             false));
  // On as chosen, but hidden by the preference: not available, off.
  setCloudEnabledIn(settings, true, QDate(2026, 12, 1));
  CHECK(cloudEnabledIn(settings));
  settings.setValue(kAvailable, false);
  CHECK(!cloudAvailableIn(settings));
  CHECK(!cloudEnabledIn(settings));
  // Available again by the preference; the choice counts again.
  settings.setValue(kAvailable, true);
  CHECK(cloudAvailableIn(settings));
  CHECK(cloudEnabledIn(settings));
  // The variable over the preference: 0 hides it, 1 shows it.
  qputenv(kAvailableVariable, "0");
  CHECK(!cloudAvailableIn(settings));
  CHECK(!cloudEnabledIn(settings));
  settings.setValue(kAvailable, false);
  qputenv(kAvailableVariable, "1");
  CHECK(cloudAvailableIn(settings));
  CHECK(cloudEnabledIn(settings));
  // Anything else leaves it to the preference.
  qputenv(kAvailableVariable, "yes");
  CHECK(!cloudAvailableIn(settings));
  qunsetenv(kAvailableVariable);
  // A UI test of the cloud (the hook set to 1 or 0) has it available.
  qputenv(kHook, "0");
  CHECK(cloudAvailableIn(settings));
  CHECK(!cloudEnabledIn(settings));
  qputenv(kHook, "1");
  CHECK(cloudAvailableIn(settings));
  CHECK(cloudEnabledIn(settings));
  qputenv(kHook, "yes");
  CHECK(!cloudAvailableIn(settings));
  qunsetenv(kHook);
  // The variable's 0 hides it from a UI test too.
  qputenv(kHook, "1");
  qputenv(kAvailableVariable, "0");
  CHECK(!cloudAvailableIn(settings));
  CHECK(!cloudEnabledIn(settings));
  qunsetenv(kAvailableVariable);
  qunsetenv(kHook);
}

int cloudConsentTests() {
  failures = 0;
  const EnvKept hook(kHook);
  const EnvKept available(kAvailableVariable);
  QTemporaryDir folder;
  CHECK(folder.isValid());
  if (!folder.isValid()) {
    return failures;
  }
  defaultsAndHook(folder.path());
  acceptance(folder.path());
  migration(folder.path());
  commandsOffered();
  availability(folder.path());
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(cloudConsentTests);
