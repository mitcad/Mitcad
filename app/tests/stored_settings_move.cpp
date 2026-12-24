// SPDX-License-Identifier: MIT
// The settings' move from an earlier macOS preferences domain (mitcad#3940,
// platform/StoredSettingsMove.hpp): the values QSettings wrote are read
// again by QSettings from the new domain, the system's own keys stay
// behind, a domain with settings of its own is not touched, and the earlier
// domain keeps its values. On the native store, in domains named after this
// process, removed at the end.
#include "UnitTests.hpp"
#include "platform/StoredSettingsMove.hpp"

#include <cstdio>

#include <CoreFoundation/CoreFoundation.h>
#include <QByteArray>
#include <QCoreApplication>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QVariant>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "stored_settings_move.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::mac::moveStoredSettings;
using mitcad::mac::StoredSettingsMove;

// QSettings' names of a test domain: <reversed organization>.<name>.
const QString kOrganization = QStringLiteral("settings-move.tests.mitcad.org");

QString applicationOf(const char* name) {
  return QStringLiteral("%1-%2").arg(QLatin1String(name)).arg(QCoreApplication::applicationPid());
}

QString domainOf(const char* name) {
  return QStringLiteral("org.mitcad.tests.settings-move.") + applicationOf(name);
}

QVariant stored(const char* name, const QString& key) {
  QSettings settings(QSettings::NativeFormat, QSettings::UserScope, kOrganization, applicationOf(name));
  settings.setFallbacksEnabled(false);
  return settings.value(key);
}

void store(const char* name, const QString& key, const QVariant& value) {
  QSettings settings(QSettings::NativeFormat, QSettings::UserScope, kOrganization, applicationOf(name));
  settings.setValue(key, value);
  settings.sync();
}

// A key the system would write, not QSettings.
void storeSystemKey(const char* name) {
  const CFStringRef domain = domainOf(name).toCFString();
  CFPreferencesSetValue(CFSTR("NSNavLastRootDirectory"), CFSTR("~/Documents"), domain, kCFPreferencesCurrentUser,
                        kCFPreferencesAnyHost);
  CFPreferencesSynchronize(domain, kCFPreferencesCurrentUser, kCFPreferencesAnyHost);
  CFRelease(domain);
}

void remove(const char* name) {
  QSettings settings(QSettings::NativeFormat, QSettings::UserScope, kOrganization, applicationOf(name));
  settings.setFallbacksEnabled(false);
  settings.clear();
  const CFStringRef domain = domainOf(name).toCFString();
  CFPreferencesSetValue(CFSTR("NSNavLastRootDirectory"), nullptr, domain, kCFPreferencesCurrentUser,
                        kCFPreferencesAnyHost);
  CFPreferencesSynchronize(domain, kCFPreferencesCurrentUser, kCFPreferencesAnyHost);
  CFRelease(domain);
}

int storedSettingsMoveTests() {
  const QString speed = QStringLiteral("view/orbitSpeed");
  const QString recent = QStringLiteral("files/recent");
  const QString geometry = QStringLiteral("window/geometry");
  const QString systemKey = QStringLiteral("NSNavLastRootDirectory");
  const QStringList files{QStringLiteral("/tmp/a.mitcad"), QStringLiteral("/tmp/b ä.mitcad")};
  const QByteArray bytes("\x01\x00\xff@", 4);

  // A new installation: nothing to bring, nothing written.
  StoredSettingsMove move = moveStoredSettings(domainOf("new"), {domainOf("old"), domainOf("older")});
  CHECK(move.result == StoredSettingsMove::Result::Nothing);
  CHECK(!stored("new", speed).isValid());

  // The system's own keys alone are no settings, in either domain.
  storeSystemKey("old");
  storeSystemKey("new");
  move = moveStoredSettings(domainOf("new"), {domainOf("old"), domainOf("older")});
  CHECK(move.result == StoredSettingsMove::Result::Nothing);
  remove("new");

  // The values as QSettings wrote them, of the first domain with settings.
  store("old", speed, 1.5);
  store("old", recent, files);
  store("old", geometry, bytes);
  store("older", speed, 0.5);
  move = moveStoredSettings(domainOf("new"), {domainOf("old"), domainOf("older")});
  CHECK(move.result == StoredSettingsMove::Result::Moved);
  CHECK(move.from == domainOf("old"));
  CHECK(move.count == 3);
  CHECK(stored("new", speed).toDouble() == 1.5);
  CHECK(stored("new", recent).toStringList() == files);
  CHECK(stored("new", geometry).toByteArray() == bytes);
  CHECK(!stored("new", systemKey).isValid());
  // The earlier version's own settings are left to it.
  CHECK(stored("old", speed).toDouble() == 1.5);
  CHECK(stored("old", recent).toStringList() == files);

  // A later start, also after the earlier version was used again: the
  // newer values stay and a removed one does not come back.
  store("new", speed, 2.0);
  {
    QSettings settings(QSettings::NativeFormat, QSettings::UserScope, kOrganization, applicationOf("new"));
    settings.remove(recent);
  }
  store("old", speed, 0.75);
  move = moveStoredSettings(domainOf("new"), {domainOf("old"), domainOf("older")});
  CHECK(move.result == StoredSettingsMove::Result::Kept);
  CHECK(stored("new", speed).toDouble() == 2.0);
  CHECK(!stored("new", recent).isValid());

  // The next domain, where the first has none.
  remove("new");
  remove("old");
  move = moveStoredSettings(domainOf("new"), {domainOf("old"), domainOf("older")});
  CHECK(move.result == StoredSettingsMove::Result::Moved);
  CHECK(move.from == domainOf("older"));
  CHECK(stored("new", speed).toDouble() == 0.5);

  for (const char* name : {"new", "old", "older"}) remove(name);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(storedSettingsMoveTests);
