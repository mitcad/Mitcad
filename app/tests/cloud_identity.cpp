// SPDX-License-Identifier: MIT
// MitCad Cloud's address and the app as an identity (mitcad-cloud#36): the
// command-line option over MITCAD_CLOUD_SERVICE over the preference over
// the default, without trailing slashes; the address shown ("MitCad Cloud:
// https://cloud-staging.mitcad.org") only when it is not the default; the
// keychain's entries differ per address and per secret, the sign-in's
// staying where it was; My Reports' notices in words.
#include "UnitTests.hpp"
#include "cloud/CloudService.hpp"
#include "report/ReportText.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cloud_identity.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QString kStaging = QStringLiteral("https://cloud-staging.mitcad.org");

void order() {
  using mitcad::cloudServiceAddressFrom;
  const QString option = kStaging;
  const QString environment = QStringLiteral("http://127.0.0.1:8080");
  const QString preference = QStringLiteral("https://cloud.example.invalid");
  CHECK(cloudServiceAddressFrom(option, environment, preference) == kStaging);
  CHECK(cloudServiceAddressFrom(QString(), environment, preference) == environment);
  CHECK(cloudServiceAddressFrom(QStringLiteral("  "), QString(), preference) == preference);
  CHECK(cloudServiceAddressFrom(QString(), QString(), QString()) == QLatin1String("https://cloud.mitcad.org"));
  // The form the service signs and the sign-in's key: no trailing slash.
  CHECK(cloudServiceAddressFrom(QStringLiteral(" https://cloud-staging.mitcad.org// "), QString(), QString()) ==
        kStaging);
  CHECK(mitcad::cloudDefaultService() == QLatin1String("https://cloud.mitcad.org"));
}

void shown() {
  CHECK(mitcad::cloudServiceIsDefault(QStringLiteral("https://cloud.mitcad.org")));
  CHECK(mitcad::cloudServiceIsDefault(QStringLiteral("https://cloud.mitcad.org/")));
  CHECK(mitcad::cloudServiceIsDefault(QStringLiteral("HTTPS://Cloud.MitCad.org")));
  CHECK(!mitcad::cloudServiceIsDefault(kStaging));
  CHECK(!mitcad::cloudServiceIsDefault(QStringLiteral("http://cloud.mitcad.org")));
  CHECK(!mitcad::cloudServiceIsDefault(QStringLiteral("https://cloud.mitcad.org:8443")));
  CHECK(!mitcad::cloudServiceIsDefault(QStringLiteral("https://cloud.mitcad.org/test")));
  CHECK(mitcad::cloudServiceNote(QStringLiteral("https://cloud.mitcad.org")).isEmpty());
  CHECK(mitcad::cloudServiceNote(kStaging + QLatin1Char('/')) ==
        QLatin1String("MitCad Cloud: https://cloud-staging.mitcad.org"));
}

void keychain() {
  using mitcad::CloudSecret;
  using mitcad::cloudKeychainEntry;
  const QString production = QStringLiteral("https://cloud.mitcad.org");
  // The sign-in's entry as before: the address itself.
  CHECK(cloudKeychainEntry(production, CloudSecret::RefreshToken) == production);
  CHECK(cloudKeychainEntry(production + QLatin1Char('/'), CloudSecret::RefreshToken) == production);
  // Staging's and production's never mix, nor the token and the key.
  CHECK(cloudKeychainEntry(production, CloudSecret::InstallationKey) !=
        cloudKeychainEntry(kStaging, CloudSecret::InstallationKey));
  CHECK(cloudKeychainEntry(production, CloudSecret::RefreshToken) !=
        cloudKeychainEntry(kStaging, CloudSecret::RefreshToken));
  CHECK(cloudKeychainEntry(kStaging, CloudSecret::InstallationKey) !=
        cloudKeychainEntry(kStaging, CloudSecret::RefreshToken));
  CHECK(cloudKeychainEntry(kStaging, CloudSecret::InstallationKey) ==
        QLatin1String("https://cloud-staging.mitcad.org installation key"));
}

void notices() {
  namespace report = mitcad::report;
  const QString title = QStringLiteral("Bug: Sketch snaps to the wrong point");
  CHECK(report::cloudNoticeText(QStringLiteral("feedback.reply"), title, QStringLiteral("Which version?")) ==
        QStringLiteral("MitCad's team replied to “Bug: Sketch snaps to the wrong point”: Which version?"));
  CHECK(report::cloudNoticeText(QStringLiteral("feedback.reply"), title, QString()) ==
        QStringLiteral("MitCad's team replied to “Bug: Sketch snaps to the wrong point”."));
  CHECK(report::cloudNoticeText(QStringLiteral("feedback.status"), title, QStringLiteral("needs_info")) ==
        QStringLiteral("“Bug: Sketch snaps to the wrong point” is now Needs info."));
  CHECK(report::cloudNoticeText(QStringLiteral("feedback.merged"), title, QStringLiteral("#12")) ==
        QStringLiteral("“Bug: Sketch snaps to the wrong point” was joined to another issue."));
  CHECK(report::cloudNoticeText(QStringLiteral("social.follow"), title, QString()) == title);
  // A long reply is cut to its start.
  const QString notice =
      report::cloudNoticeText(QStringLiteral("feedback.reply"), title, QString(300, QLatin1Char('x')));
  CHECK(notice.size() < 200 && notice.endsWith(QStringLiteral("…")));
}

int cloudIdentityTests() {
  failures = 0;
  order();
  shown();
  keychain();
  notices();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(cloudIdentityTests);
