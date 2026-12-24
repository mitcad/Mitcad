// SPDX-License-Identifier: MIT
// MitCad links (mitcad#2403), the parts in Qt Core: what a start's argument
// is a link; the forwarding socket's name (per settings and user, in the
// user's own folder); a forwarding connection's bytes (one line, bounded,
// text only); the policy (MitCad Cloud off, links off, ask, open) and the
// preferences' defaults; and the words a person reads never carry an id.
// The parser itself is the core's (core/cloud/src/link.rs, its tests).
#include "UnitTests.hpp"
#include "cloud/CloudLinkData.hpp"

#include <cstdio>

#include <QByteArray>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cloud_links.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

void arguments() {
  using mitcad::links::isLink;
  CHECK(isLink(QStringLiteral("mitcad://cloud/open?project=x")));
  CHECK(isLink(QStringLiteral("MitCad:anything")));
  CHECK(!isLink(QStringLiteral("/home/ada/mitcad://x.mitcad")));
  CHECK(!isLink(QStringLiteral("C:\\designs\\gearbox.mitcad")));
  CHECK(!isLink(QStringLiteral("mitcad.mitcad")));
  CHECK(!isLink(QString()));
}

void socketNames() {
  using mitcad::links::socketNameFor;
  const QString one = socketNameFor(QStringLiteral("/a/settings.ini"), QStringLiteral("ada"), QStringLiteral("/run/user/1000"));
  CHECK(one == socketNameFor(QStringLiteral("/a/settings.ini"), QStringLiteral("ada"), QStringLiteral("/run/user/1000")));
  // Another user, other settings (a UI test's): another socket.
  CHECK(one != socketNameFor(QStringLiteral("/a/settings.ini"), QStringLiteral("ben"), QStringLiteral("/run/user/1000")));
  CHECK(one != socketNameFor(QStringLiteral("/b/settings.ini"), QStringLiteral("ada"), QStringLiteral("/run/user/1000")));
  CHECK(one.contains(QStringLiteral("mitcad-links-")));
#ifdef Q_OS_WIN
  // A pipe's name, no folder.
  CHECK(!one.contains(QLatin1Char('/')) && !one.contains(QLatin1Char('\\')));
#else
  // In the user's own runtime folder.
  CHECK(one.startsWith(QStringLiteral("/run/user/1000/mitcad-links-")));
#endif
}

void forwardedBytes() {
  using mitcad::links::kMaxForwardedBytes;
  using mitcad::links::readForwarded;
  using State = mitcad::links::Received::State;
  CHECK(readForwarded(QByteArray()).state == State::Waiting);
  CHECK(readForwarded("mitcad://cloud/open?project=x").state == State::Waiting);
  const auto one = readForwarded("mitcad://cloud/open?project=x\r\n");
  CHECK(one.state == State::Link && one.link == QStringLiteral("mitcad://cloud/open?project=x"));
  // One link per connection: what follows the first line is not read.
  const auto first = readForwarded("mitcad://a\nmitcad://b\n");
  CHECK(first.state == State::Link && first.link == QStringLiteral("mitcad://a"));
  // Bounded: refused once more than the limit came without a line's end.
  CHECK(readForwarded(QByteArray(kMaxForwardedBytes, 'a')).state == State::Waiting);
  CHECK(readForwarded(QByteArray(kMaxForwardedBytes + 1, 'a')).state == State::TooLong);
  CHECK(readForwarded(QByteArray(kMaxForwardedBytes + 1, 'a') + '\n').state == State::TooLong);
  // Text only.
  CHECK(readForwarded(QByteArray("mitcad://\xff\xfe\n")).state == State::NotText);
  CHECK(readForwarded(QByteArray("mitcad://a\0b\n", 13)).state == State::NotText);
}

void policyAndPreferences(const QString& folder) {
  using namespace mitcad::links;
  CHECK(policyFor(false, true, true) == Policy::CloudOff);
  CHECK(policyFor(false, false, false) == Policy::CloudOff);
  CHECK(policyFor(true, false, true) == Policy::LinksOff);
  CHECK(policyFor(true, true, true) == Policy::Ask);
  CHECK(policyFor(true, true, false) == Policy::Open);
  QSettings settings(folder + QStringLiteral("/links.ini"), QSettings::IniFormat);
  // On and asking by default (owner 24.11.2026).
  CHECK(cloudLinksOnIn(settings));
  CHECK(cloudLinksAskIn(settings));
  setCloudLinksAskIn(settings, false);
  CHECK(!cloudLinksAskIn(settings));
  setCloudLinksOnIn(settings, false);
  CHECK(!cloudLinksOnIn(settings));
  // Never the group "general" (docs/development.md).
  for (const QString& key : settings.allKeys()) {
    CHECK(key.startsWith(QStringLiteral("links/")));
  }
}

void words() {
  using namespace mitcad::links;
  // The settings are named; no id, no address of the link.
  CHECK(cloudOffText().contains(QStringLiteral("Preferences › MitCad Cloud")));
  CHECK(linksOffText().contains(QStringLiteral("Open MitCad Cloud links")));
  CHECK(confirmFrom(QStringLiteral("Example Machines"), QStringLiteral("cloud.mitcad.org")) ==
        QStringLiteral("By Example Machines, from MitCad Cloud at cloud.mitcad.org."));
  CHECK(!refusedText().isEmpty());
}

// The panel of a link to someone else's publication (mitcad#2459): a
// design's row is its path without ".mitcad"; the dim lines name the
// author and the license, or say it is missing; the log names paths, never
// an id.
void copyPanelWords() {
  using namespace mitcad::links;
  CHECK(designRowText(QStringLiteral("hex-key-holder.mitcad")) == QStringLiteral("hex-key-holder"));
  CHECK(designRowText(QStringLiteral("parts/Bracket.MITCAD")) == QStringLiteral("parts/Bracket"));
  CHECK(designRowText(QStringLiteral("/parts/notes.txt")) == QStringLiteral("parts/notes.txt"));
  CHECK(designRowText(QStringLiteral("parts\\clip.mitcad")) == QStringLiteral("parts/clip"));
  CHECK(copyAuthorLine(QStringLiteral(" Cleo Example ")) == QStringLiteral("By Cleo Example"));
  CHECK(copyAuthorLine(QString()).isEmpty());
  CHECK(copyLicenceLine(QStringLiteral("MIT")) == QStringLiteral("License: MIT"));
  CHECK(copyLicenceLine(QStringLiteral("  ")) == QStringLiteral("No license given"));
  CHECK(copyPanelTitle() == QStringLiteral("MitCad Cloud Link"));
  CHECK(copyPanelLog({QStringLiteral("a.mitcad"), QStringLiteral("b.mitcad")}, QStringLiteral("b.mitcad")) ==
        QStringLiteral("Cloud link panel: shown, 2 designs (a.mitcad | b.mitcad), selected b.mitcad"));
  CHECK(copyPanelLog({}, QString()) == QStringLiteral("Cloud link panel: shown, 0 designs (), selected none"));
}

// The tutorials' link (mitcad#2401): a lesson, its course, the setting
// named; no id.
void lessonWords() {
  using namespace mitcad::links;
  CHECK(cloudOffLessonText().contains(QStringLiteral("lesson")));
  CHECK(cloudOffLessonText().contains(QStringLiteral("Preferences › MitCad Cloud")));
  CHECK(confirmLessonQuestion(QStringLiteral("Your first sketch")) ==
        QStringLiteral("Open the lesson “Your first sketch” from MitCad Cloud?"));
  const QString detail = confirmLessonDetail(QStringLiteral("Cleo Example"), QStringLiteral("cloud.mitcad.org"),
                                             QStringLiteral("Sketch basics"));
  CHECK(detail.startsWith(QStringLiteral("By Cleo Example, from MitCad Cloud at cloud.mitcad.org.")));
  CHECK(detail.contains(QStringLiteral("“Sketch basics”")) && detail.contains(QStringLiteral("Help › Tutorials")));
  CHECK(confirmLessonDetail(QString(), QStringLiteral("cloud.mitcad.org"), QStringLiteral("Sketch basics"))
            .startsWith(QStringLiteral("From MitCad Cloud at cloud.mitcad.org.")));
}

// The Community library's link (mitcad#6182): the setting named, and what
// the service does not have in words, never an id or a code.
void componentWords() {
  using namespace mitcad::links;
  CHECK(cloudOffComponentText().contains(QStringLiteral("component")));
  CHECK(cloudOffComponentText().contains(QStringLiteral("Preferences › MitCad Cloud")));
  QStringList said;
  for (const char* code : {"library_missing", "version_missing", "component_missing"}) {
    const QString text = missingComponentText(QString::fromLatin1(code));
    CHECK(!text.isEmpty() && !text.contains(QLatin1Char('_')) && !said.contains(text));
    said << text;
  }
  CHECK(missingComponentText(QStringLiteral("not_found")).isEmpty());
  CHECK(missingComponentText(QString()).isEmpty());
}

int cloudLinksTests() {
  failures = 0;
  QTemporaryDir folder;
  arguments();
  socketNames();
  forwardedBytes();
  policyAndPreferences(folder.path());
  words();
  copyPanelWords();
  lessonWords();
  componentWords();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(cloudLinksTests);
