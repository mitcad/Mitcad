// SPDX-License-Identifier: MIT
// The tutorial sources and MitCad Cloud courses the user trusts
// (mitcad#2679, tutorials/TutorialSources.hpp, docs/tutorials.md "Trusted
// sources"), and what that trust lets a tutorial do
// (webbrowser/TutorialPageRules.hpp): MitCad's public repository is trusted
// as it is; a source added through Add Source is trusted (after the
// warning) and kept so in the settings; a source added before that is
// listed but not confirmed until the user confirms it once; a course is
// trusted per service and publication id; removing a source or a course
// removes its trust; without the browser's sandbox a trusted source opens
// and one not trusted is refused; the outward commands stay the public
// repository's only.
#include "UnitTests.hpp"
#include "cloud/CloudLinkData.hpp"
#include "tutorials/TutorialSources.hpp"
#include "webbrowser/TutorialPageRules.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QSettings>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "tutorial_trust.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
namespace rules = mitcad::tutorialrules;

const QString kOwn = QStringLiteral("https://example.com/courses/cad.git");
const QString kOlder = QStringLiteral("/home/someone/courses/older");
const QString kService = QStringLiteral("https://cloud.example.org");
const QString kCourse = QStringLiteral("5f1c2a64-0d55-4c43-9a3e-1b3c0f6d8e21");

// The rule's trust as the window gives it: a source's standing.
rules::TutorialTrust ruleTrust(SourceTrust trust) {
  switch (trust) {
  case SourceTrust::PublicRepository:
    return rules::TutorialTrust::PublicRepository;
  case SourceTrust::Trusted:
    return rules::TutorialTrust::TrustedByUser;
  case SourceTrust::NotConfirmed:
  case SourceTrust::Unknown:
    break;
  }
  return rules::TutorialTrust::NotTrusted;
}

// Whether a tutorial of `trust` opens where the browser has no sandbox
// (Linux without user namespaces, Windows, macOS), outside a test run.
bool opensWithoutSandbox(rules::TutorialTrust trust) {
  rules::BrowserIsolation isolation;
  isolation.sandbox = rules::BrowserSandbox::Unsupported;
  const rules::TutorialOpening opening = rules::tutorialOpening(trust, isolation, false);
  return opening == rules::TutorialOpening::Allowed || opening == rules::TutorialOpening::AllowedTrusted;
}

void publicRepositoryTests() {
  // The defaults: the public repository listed, nothing trusted by the
  // user, and the public repository trusted as it is.
  QSettings().remove(QStringLiteral("tutorials"));
  const TutorialSettings settings = TutorialSettings::load();
  CHECK(settings.trusted.isEmpty());
  CHECK(tutorialSourceTrust(settings, QString::fromLatin1(kPublicTutorials)) == SourceTrust::PublicRepository);
  CHECK(tutorialSourceTrust(settings, QStringLiteral("https://www.github.com/mitcad/tutorials")) ==
        SourceTrust::PublicRepository);
  // Also when it was removed from the list.
  TutorialSettings none = settings;
  CHECK(none.remove(QString::fromLatin1(kPublicTutorials)));
  CHECK(tutorialSourceTrust(none, QString::fromLatin1(kPublicTutorials)) == SourceTrust::PublicRepository);
  CHECK(opensWithoutSandbox(ruleTrust(SourceTrust::PublicRepository)));
}

void addedSourceTests() {
  QSettings().remove(QStringLiteral("tutorials"));
  // Add Source after the warning: listed and trusted, kept so.
  TutorialSettings settings = TutorialSettings::load();
  CHECK(!settings.trust(kOwn)); // not listed: nothing to trust
  CHECK(settings.add(kOwn));
  CHECK(tutorialSourceTrust(settings, kOwn) == SourceTrust::NotConfirmed);
  CHECK(settings.trust(kOwn));
  CHECK(settings.trust(kOwn)); // once
  CHECK(settings.trusted.size() == 1);
  settings.save();
  const TutorialSettings loaded = TutorialSettings::load();
  CHECK(loaded.trusts(kOwn));
  // Keyed by the repository: another form of its address is the same source.
  CHECK(loaded.trusts(QStringLiteral("https://user@www.example.com/courses/cad/")));
  CHECK(!loaded.trusts(QStringLiteral("https://example.com/courses/other.git")));
  CHECK(tutorialSourceTrust(loaded, kOwn) == SourceTrust::Trusted);
  CHECK(opensWithoutSandbox(ruleTrust(tutorialSourceTrust(loaded, kOwn))));
}

void olderSourceTests() {
  // A source listed before trust was asked for: not trusted until the user
  // confirms the warning once; refused without the sandbox till then.
  QSettings().remove(QStringLiteral("tutorials"));
  QSettings().setValue(QStringLiteral("tutorials/sources"),
                       QStringLiteral("[\"%1\",\"%2\"]").arg(QString::fromLatin1(kPublicTutorials), kOlder));
  TutorialSettings settings = TutorialSettings::load();
  CHECK(settings.lists(kOlder));
  CHECK(!settings.trusts(kOlder));
  CHECK(tutorialSourceTrust(settings, kOlder) == SourceTrust::NotConfirmed);
  CHECK(!opensWithoutSandbox(ruleTrust(tutorialSourceTrust(settings, kOlder))));
  // With the sandbox it opens as before.
  rules::BrowserIsolation sandboxed;
  sandboxed.sandbox = rules::BrowserSandbox::On;
  CHECK(rules::tutorialOpening(ruleTrust(tutorialSourceTrust(settings, kOlder)), sandboxed, false) ==
        rules::TutorialOpening::Allowed);
  // Confirmed once: trusted from then on.
  CHECK(settings.trust(kOlder));
  settings.save();
  CHECK(tutorialSourceTrust(TutorialSettings::load(), kOlder) == SourceTrust::Trusted);
  // A source no longer listed is not asked about: refused without the
  // sandbox, in words.
  CHECK(tutorialSourceTrust(settings, QStringLiteral("/somewhere/else")) == SourceTrust::Unknown);
  CHECK(tutorialSourceTrust(settings, QString()) == SourceTrust::Unknown);
  CHECK(!opensWithoutSandbox(ruleTrust(SourceTrust::Unknown)));
}

void removalTests() {
  QSettings().remove(QStringLiteral("tutorials"));
  TutorialSettings settings = TutorialSettings::load();
  CHECK(settings.add(kOwn));
  CHECK(settings.trust(kOwn));
  settings.save();
  // Removed: its trust goes with it; added again, it is asked about again.
  TutorialSettings removed = TutorialSettings::load();
  CHECK(removed.remove(kOwn));
  CHECK(removed.trusted.isEmpty());
  removed.save();
  TutorialSettings again = TutorialSettings::load();
  CHECK(again.trusted.isEmpty());
  CHECK(again.add(kOwn));
  CHECK(tutorialSourceTrust(again, kOwn) == SourceTrust::NotConfirmed);
}

void cloudCourseTests() {
  QSettings().remove(QStringLiteral("tutorials"));
  CHECK(cloudServiceKey(QStringLiteral(" https://cloud.example.org/ ")) == kService);
  CHECK(!cloudCourseTrusted(kService, kCourse));
  // Confirmed in its link's dialog: trusted per service and publication id.
  trustCloudCourse(kService, kCourse);
  trustCloudCourse(kService + QLatin1Char('/'), kCourse); // the same course once
  CHECK(cloudCourseTrusted(kService, kCourse));
  CHECK(cloudCourseTrusted(kService + QLatin1Char('/'), kCourse));
  CHECK(!cloudCourseTrusted(QStringLiteral("https://other.example.org"), kCourse));
  CHECK(!cloudCourseTrusted(kService, QStringLiteral("another-course")));
  CHECK(!cloudCourseTrusted(QString(), kCourse));
  CHECK(!cloudCourseTrusted(kService, QString()));
  // In the settings, not in the course's folder; no source becomes trusted.
  CHECK(QSettings().contains(QStringLiteral("tutorials/trusted_courses")));
  CHECK(TutorialSettings::load().trusted.isEmpty());
  CHECK(opensWithoutSandbox(rules::TutorialTrust::TrustedByUser));
  // Its link's question: asked when the policy asks, and for a course not
  // trusted yet also after Don't ask again (the warning is in it).
  CHECK(links::lessonQuestionShown(true, false));
  CHECK(links::lessonQuestionShown(false, false));
  CHECK(links::lessonQuestionShown(true, true));
  CHECK(!links::lessonQuestionShown(false, true));
  // Removed (Update, when the service no longer serves it): forgotten.
  forgetCloudCourse(kService, kCourse);
  CHECK(!cloudCourseTrusted(kService, kCourse));
  forgetCloudCourse(kService, kCourse); // nothing left to forget
  CHECK(!cloudCourseTrusted(kService, kCourse));
}

void outwardTests() {
  // Trust lets a tutorial open without the sandbox, nothing more: the
  // outward commands stay the public repository's (MainWindow's
  // m_tutorialTrusted is tutorialFromPublicSource, never the user's trust).
  QSettings().remove(QStringLiteral("tutorials"));
  TutorialSettings settings = TutorialSettings::load();
  CHECK(settings.add(kOwn));
  CHECK(settings.trust(kOwn));
  CHECK(tutorialSourceTrust(settings, kOwn) == SourceTrust::Trusted);
  CHECK(!tutorialFromPublicSource(kOwn));
  CHECK(tutorialFromPublicSource(QString::fromLatin1(kPublicTutorials)));
  CHECK(guideCommandOutward(QStringLiteral("file.export")));
  CHECK(guideCommandOutward(QStringLiteral("cloud.publish")));
  CHECK(!guideCommandOutward(QStringLiteral("sketch.create")));
}

void warningTests() {
  // In words: the author's scripts, a flaw of the browser, whose authors
  // the user trusts.
  for (const QString& warning : {tutorialSourceWarning(), cloudCourseWarning()}) {
    CHECK(warning.contains(QStringLiteral("scripts")));
    CHECK(warning.contains(QStringLiteral("flaw")));
    CHECK(warning.contains(QStringLiteral("authors you trust")));
  }
}

} // namespace

int tutorialTrustTests() {
  failures = 0;
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("tutorial_trust"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  publicRepositoryTests();
  addedSourceTests();
  olderSourceTests();
  removalTests();
  cloudCourseTests();
  outwardTests();
  warningTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(tutorialTrustTests);
