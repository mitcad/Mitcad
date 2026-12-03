// SPDX-License-Identifier: MIT
#include "CloudConsent.hpp"

#include <QSettings>

namespace mitcad {
namespace {

const QString kEnabled = QStringLiteral("cloud/enabled");
const QString kTermsVersion = QStringLiteral("cloud/termsVersion");
const QString kTermsAccepted = QStringLiteral("cloud/termsAccepted");
const QString kAvailable = QStringLiteral("cloud/available");

// The test hook's value: "1", "0", or another (the preference decides).
QString testHook() { return qEnvironmentVariable("MITCAD_TEST_CLOUD_ENABLED"); }

// On or off as the person chose (or the test hook says), available or not.
bool chosenOn(const QSettings& settings) {
  const QString test = testHook();
  if (test == QLatin1String("1")) {
    return true;
  }
  if (test == QLatin1String("0")) {
    return false;
  }
  return settings.value(kEnabled, false).toBool();
}

} // namespace

bool cloudAvailableIn(const QSettings& settings) {
  const QString run = qEnvironmentVariable("MITCAD_CLOUD_AVAILABLE");
  if (run == QLatin1String("1")) {
    return true;
  }
  if (run == QLatin1String("0")) {
    return false;
  }
  // A UI test of the cloud's journeys says whether it starts on or off.
  const QString test = testHook();
  if (test == QLatin1String("1") || test == QLatin1String("0")) {
    return true;
  }
  // Available unless the preference hides it (mitcad#3094).
  return settings.value(kAvailable, true).toBool();
}

bool cloudAvailable() {
  // Once for the run: every window, page and command sees the same.
  static const bool available = cloudAvailableIn(QSettings());
  return available;
}

bool cloudEnabledIn(const QSettings& settings) { return cloudAvailableIn(settings) && chosenOn(settings); }

bool cloudEnabled() { return cloudAvailable() && chosenOn(QSettings()); }

void setCloudEnabledIn(QSettings& settings, bool on, const QDate& today) {
  settings.setValue(kEnabled, on);
  if (on) {
    settings.setValue(kTermsVersion, QString::fromLatin1(kCloudTermsVersion));
    settings.setValue(kTermsAccepted, today.toString(Qt::ISODate));
  }
}

void setCloudEnabled(bool on) {
  const bool was = cloudEnabled();
  QSettings settings;
  setCloudEnabledIn(settings, on, QDate::currentDate());
  settings.sync();
  if (was != cloudEnabled()) {
    emit CloudConsent::instance().enabledChanged(cloudEnabled());
  }
}

QDate cloudTermsAccepted() {
  return QDate::fromString(QSettings().value(kTermsAccepted).toString(), Qt::ISODate);
}

QString cloudTermsVersion() { return QSettings().value(kTermsVersion).toString(); }

QString cloudTermsUrl(const QString& service) { return service + QStringLiteral("/terms"); }

QString cloudPrivacyUrl(const QString& service) { return service + QStringLiteral("/privacy"); }

bool migrateCloudEnabled(QSettings& settings, bool hasKeptSignIn, const QDate& today) {
  if (settings.contains(kEnabled) || !hasKeptSignIn) {
    return false;
  }
  setCloudEnabledIn(settings, true, today);
  return true;
}

bool cloudEnabledWritten(const QSettings& settings) { return settings.contains(kEnabled); }

bool cloudCommandOffered(const QString& id, bool on, bool signedIn) {
  return cloudCommandOffered(id, cloudAvailable(), on, signedIn);
}

bool cloudCommandOffered(const QString& id, bool available, bool on, bool signedIn) {
  // Not available (mitcad#2988): none, Turn on MitCad Cloud… neither.
  if (!available) {
    return false;
  }
  if (id == QLatin1String("cloud.turn_on")) {
    return !on;
  }
  if (id == QLatin1String("cloud.sign_in")) {
    return on && !signedIn;
  }
  // File › Share always offers publishing (owner 27.11.2026): while off it
  // turns MitCad Cloud on first.
  if (id == QLatin1String("cloud.publish_design")) {
    return true;
  }
  return on;
}

CloudConsent& CloudConsent::instance() {
  static CloudConsent* consent = new CloudConsent;
  return *consent;
}

} // namespace mitcad
