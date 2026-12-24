// SPDX-License-Identifier: MIT
#include "UpdateSettings.hpp"
#include "UpdatePlatform.hpp"
#include "framework/TrialIdentity.hpp"

#include <optional>

#include <QSettings>
#include <QtGlobal>

// The trial keys built in (packaging/trial-key.txt, mitcad#5973), white
// space between them; empty while the file holds none.
#ifndef MITCAD_TRIAL_KEY
#define MITCAD_TRIAL_KEY ""
#endif

// The CMake option MITCAD_UPDATE_TEST_HOOKS (mitcad#921): 1 in a test
// build, which reads the tests' environment variables; never in a release.
#ifndef MITCAD_UPDATE_TEST_HOOKS
#define MITCAD_UPDATE_TEST_HOOKS 0
#endif

namespace mitcad {
namespace {

const QString kAutomatic = QStringLiteral("updates/automatic");
const QString kChannel = QStringLiteral("updates/channel");
const QString kSkipped = QStringLiteral("updates/skipped");
const QString kLastCheck = QStringLiteral("updates/lastCheck");
const QString kHintShown = QStringLiteral("updates/hintShown");

const QString kStableManifest =
    QStringLiteral("https://github.com/mitcad/Mitcad/releases/latest/download/update-manifest.json");
// Unauthenticated: one request a day stays far below GitHub's rate limit.
const QString kReleases = QStringLiteral("https://api.github.com/repos/mitcad/Mitcad/releases?per_page=20");

// The tests' variables (docs/updates.md#the-test-hooks), which only a build with
// MITCAD_UPDATE_TEST_HOOKS reads.
const char* const kTestVariables[] = {"MITCAD_UPDATE_URL", "MITCAD_UPDATE_RELEASES_URL", "MITCAD_UPDATE_TEST_KEY",
                                      "MITCAD_UPDATE_TEST_CA", kTestVersionVariable};

const QString kSkippedRelease = QStringLiteral("updates/skippedRelease");
const QString kUntestedBuilds = QStringLiteral("updates/untestedBuilds");

#if MITCAD_UPDATE_TEST_HOOKS
// The public half of the UI tests' own trial key (its private half is in
// tools/ui-trial-test.sh, worth nothing): only a test build has it, for the
// stand-in service on this computer alone.
const QString kTestTrialKey = QStringLiteral("07b0271005ab4a0394f591f3e53afac5c482af9ce347a443c203d1d96acae5eb");
#endif

} // namespace

UpdateSettings UpdateSettings::load() {
  const QSettings settings;
  UpdateSettings updates;
  updates.automatic = settings.value(kAutomatic, updates.automatic).toBool();
  updates.channel = settings.value(kChannel).toString() == QStringLiteral("prerelease") ? Channel::Prerelease
                                                                                         : Channel::Stable;
  updates.skippedVersion = settings.value(kSkipped).toString();
  updates.lastCheck = QDateTime::fromString(settings.value(kLastCheck).toString(), Qt::ISODate);
  updates.hintShown = settings.value(kHintShown, false).toBool();
  updates.skippedRelease = settings.value(kSkippedRelease).toString();
  updates.untestedBuilds = settings.value(kUntestedBuilds, false).toBool();
  return updates;
}

void UpdateSettings::save() const {
  QSettings settings;
  settings.setValue(kAutomatic, automatic);
  settings.setValue(kChannel, channel == Channel::Prerelease ? QStringLiteral("prerelease") : QStringLiteral("stable"));
  settings.setValue(kSkipped, skippedVersion);
  settings.setValue(kLastCheck, lastCheck.isValid() ? lastCheck.toUTC().toString(Qt::ISODate) : QString());
  settings.setValue(kHintShown, hintShown);
  // Only a trial writes its own two.
  if (trialIdentity()) {
    settings.setValue(kSkippedRelease, skippedRelease);
    settings.setValue(kUntestedBuilds, untestedBuilds);
  }
}

bool updatesDisabledByAdministrator() {
  const QByteArray variable = qgetenv("MITCAD_NO_UPDATE_CHECK").trimmed();
  if (!variable.isEmpty() && variable != "0") {
    return true;
  }
#ifdef _WIN32
  // Not QSettings' default format, which tests point at an INI file.
  const QSettings policy(QStringLiteral(R"(HKEY_LOCAL_MACHINE\SOFTWARE\Policies\Mitcad\Mitcad)"),
                         QSettings::NativeFormat);
  if (policy.value(QStringLiteral("DisableUpdateCheck"), 0).toInt() != 0) {
    return true;
  }
#endif
  return false;
}

bool updateTestHooksBuiltIn() { return MITCAD_UPDATE_TEST_HOOKS != 0; }

bool UpdateSource::allows(const QUrl& url) const {
  if (!url.isValid()) {
    return false;
  }
  if (url.scheme() == QStringLiteral("https")) {
    return true;
  }
  const QUrl service(testService);
  return !testService.isEmpty() && url.scheme() == QStringLiteral("http") && url.host() == service.host() &&
         url.port() == service.port();
}

UpdateSource UpdateSource::fromEnvironment() {
  UpdateSource source;
  source.manifestUrl = kStableManifest;
  source.releasesUrl = kReleases;
  source.builtInKeys = QStringLiteral(MITCAD_UPDATE_KEY).trimmed();
  source.keys = source.builtInKeys;
  source.currentVersion = QStringLiteral(MITCAD_VERSION);
  source.platform = updateBuildPlatform();
  for (const char* const variable : kTestVariables) {
    if (!qEnvironmentVariableIsEmpty(variable)) {
      source.testVariables.append(QString::fromLatin1(variable));
    }
  }
  if (const std::optional<TrialIdentity>& trial = trialIdentity()) {
    // A trial version (mitcad#5973): its own version, channel and keys; the
    // tests' variables are not read, in a test build either.
    source.currentVersion = trial->version;
    source.trialChannel = trial->channel;
    source.trialKeys = QStringLiteral(MITCAD_TRIAL_KEY).trimmed();
#if MITCAD_UPDATE_TEST_HOOKS
    if (trial->testService()) {
      // The stand-in service on this computer also stands in for the
      // release server: its manifest, signed with the same test key.
      source.testService = trial->cloudAddress;
      source.manifestUrl = trial->cloudAddress + QStringLiteral("/fake/trials-release-manifest");
      source.releasesUrl = trial->cloudAddress + QStringLiteral("/fake/trials-releases");
      source.keys = kTestTrialKey;
      source.trialKeys = kTestTrialKey;
      source.testSource = true;
    }
#endif
    return source;
  }
#if MITCAD_UPDATE_TEST_HOOKS
  // A test build (mitcad#921): the tests' server, key, certificate and
  // version.
  source.manifestUrl = qEnvironmentVariable("MITCAD_UPDATE_URL", kStableManifest);
  source.releasesUrl = qEnvironmentVariable("MITCAD_UPDATE_RELEASES_URL", kReleases);
  const QString testKey = qEnvironmentVariable("MITCAD_UPDATE_TEST_KEY").trimmed();
  if (!testKey.isEmpty()) {
    source.keys = source.keys.isEmpty() ? testKey : source.keys + QLatin1Char(' ') + testKey;
  }
  source.testCertificates = qEnvironmentVariable("MITCAD_UPDATE_TEST_CA");
  source.currentVersion = qEnvironmentVariable(kTestVersionVariable, QStringLiteral(MITCAD_VERSION));
  source.testSource = source.manifestUrl != kStableManifest || source.releasesUrl != kReleases ||
                      !testKey.isEmpty() || !source.testCertificates.isEmpty();
#endif
  return source;
}

QStringList UpdateSource::describe() const {
  const qsizetype builtIn = builtInKeys.split(QLatin1Char(' '), Qt::SkipEmptyParts).size();
  QString verified = builtIn == 0 ? QStringLiteral("no built-in release key")
                                  : QStringLiteral("%1 built-in release key(s)").arg(builtIn);
  if (keys != builtInKeys) {
    verified += QStringLiteral(" and the test key");
  }
  QStringList lines;
  lines.append(QStringLiteral("Update source: manifest at %1, releases at %2, %3")
                   .arg(manifestUrl, releasesUrl, verified));
  if (!trialChannel.isEmpty()) {
    const qsizetype trial = trialKeys.split(QLatin1Char(' '), Qt::SkipEmptyParts).size();
    lines.append(QStringLiteral("Update source: the trial channel %1, %2")
                     .arg(trialChannel, trial == 0 ? QStringLiteral("no built-in trial key")
                                                   : QStringLiteral("%1 trial key(s)").arg(trial)));
  }
  if (!testVariables.isEmpty()) {
    const QString names = testVariables.join(QStringLiteral(", "));
    const QString line = !trialChannel.isEmpty()
                             ? QStringLiteral("Update source: a trial version ignores %1")
                         : updateTestHooksBuiltIn()
                             ? QStringLiteral("Update source: this test build reads %1 (MITCAD_UPDATE_TEST_HOOKS)")
                             : QStringLiteral("Update source: this build ignores %1 (MITCAD_UPDATE_TEST_HOOKS off)");
    lines.append(line.arg(names));
  }
  return lines;
}

} // namespace mitcad
