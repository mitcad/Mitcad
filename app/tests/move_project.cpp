// SPDX-License-Identifier: MIT
// Move Project to MitCad Cloud… (mitcad#2467), the parts in Qt Core: a
// local project's designs listed with their folders and counted, its other
// files (`.gitignore`, `.gitattributes`, `.gitkeep`, notes) named as
// staying, git's and the project's own `.mitcad/` folder left out.
#include "UnitTests.hpp"
#include "cloud/MoveProject.hpp"

#include <cstdio>
#include <initializer_list>

#include <QCoreApplication>
#include <QDir>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "move_project.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The owner's case: 5 designs in 2 folders and the git files beside them.
void listing() {
  using namespace mitcad::moving;
  const Listing listing = listingOf({QStringLiteral("frame.mitcad"), QStringLiteral("Parts/leg.mitcad"),
                                     QStringLiteral("parts/arm.MITCAD"), QStringLiteral("parts/seat.mitcad"),
                                     QStringLiteral("parts/back.mitcad"), QStringLiteral(".gitattributes"),
                                     QStringLiteral(".gitignore"), QStringLiteral("parts/.gitkeep"),
                                     QStringLiteral(".mitcad/project.json"), QStringLiteral(".mitcad/brep/ab/x.zlib"),
                                     QStringLiteral(".git/HEAD"), QStringLiteral("parts/.git/config")});
  CHECK(listing.designs.size() == 5);
  CHECK(listing.designs.first() == QStringLiteral("frame.mitcad"));
  CHECK(listing.designs.contains(QStringLiteral("parts/arm.MITCAD")));
  CHECK(listing.others == QStringList({QStringLiteral(".gitattributes"), QStringLiteral(".gitignore"),
                                       QStringLiteral("parts/.gitkeep")}));
  // The top and two folders (Parts and parts are two on a case-sensitive
  // system).
  CHECK(listing.folders().size() == 3);
  CHECK(countText(listing) == QStringLiteral("5 designs in 3 folders"));
  CHECK(othersText(listing) == QStringLiteral("3 other files stay on this computer: only designs are uploaded."));
  // Designs only: the split's and the upload's rule.
  CHECK(isDesign(QStringLiteral("parts/arm.MITCAD")));
  CHECK(!isDesign(QStringLiteral("parts/.mitcad")));
  CHECK(!isDesign(QStringLiteral("arm.mitcad.bak")));
  CHECK(!isDesign(QStringLiteral("notes.txt")));
}

#ifdef MITCAD_TEST_TRANSLATIONS_DIR
// The line about `count` releases in the build's catalogue of `language`.
QString releasesIn(const char* language, int count) {
  QTranslator catalogue;
  CHECK(catalogue.load(QDir(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR))
                           .filePath(QStringLiteral("mitcad_%1.qm").arg(QLatin1String(language)))));
  CHECK(QCoreApplication::installTranslator(&catalogue));
  mitcad::moving::Listing listing;
  listing.releases = count;
  const QString text = mitcad::moving::releasesText(listing);
  QCoreApplication::removeTranslator(&catalogue);
  return text;
}
#endif

// The releases marked in the project (mitcad#6480): counted from its
// `.mitcad/` folder, named as staying, never listed as files; the line in
// the plural forms of the catalogues (mitcad#6664), Polish having three.
void releases() {
  using namespace mitcad::moving;
  const QString design = QStringLiteral("lamp.mitcad");
  const QString first = QStringLiteral(".mitcad/releases/0123456789ab.json");
  const Listing none = listingOf({design, QStringLiteral(".mitcad/project.json"),
                                  QStringLiteral(".mitcad/releases/notes.txt")});
  CHECK(none.releases == 0);
  CHECK(releasesText(none).isEmpty());
  CHECK(milestonesText(none).isEmpty());
  // Milestones (mitcad#8118) are told, and are no releases.
  const Listing marked = listingOf({design, QStringLiteral(".mitcad/milestones/0123456789ab.json")});
  CHECK(marked.releases == 0 && marked.others.isEmpty());
  CHECK(!milestonesText(marked).isEmpty());
  const Listing one = listingOf({design, first});
  CHECK(one.releases == 1);
  CHECK(one.others.isEmpty());
  const Listing two = listingOf({design, first, QStringLiteral(".mitcad/releases/ba9876543210.json")});
  CHECK(two.releases == 2);
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  CHECK(releasesIn("en", one.releases) ==
        QStringLiteral("1 release stays marked only in the local project: MitCad Cloud keeps no releases."));
  CHECK(releasesIn("en", two.releases) ==
        QStringLiteral("2 releases stay marked only in the local project: MitCad Cloud keeps no releases."));
  CHECK(releasesIn("pl", 1).startsWith(QStringLiteral("1 wydanie pozostaje ")));
  CHECK(releasesIn("pl", 2).startsWith(QStringLiteral("2 wydania pozostają ")));
  CHECK(releasesIn("pl", 5).startsWith(QStringLiteral("5 wydań pozostaje ")));
#endif
}

// All saved history, interrupted (mitcad#6491): which designs' versions wait
// for the next upload and which could not all go; the projects of a project
// per folder told together.
void savedVersions() {
  using namespace mitcad::moving;
  const auto answer = [](const QJsonArray& waiting, const QJsonArray& leftOut) {
    return QJsonObject{{QStringLiteral("status"), QJsonObject{{QStringLiteral("history_waiting"), waiting}}},
                       {QStringLiteral("uploaded"), QJsonObject{{QStringLiteral("history_left_out"), leftOut}}}};
  };
  CHECK(savedVersionsText({}).isEmpty());
  CHECK(savedVersionsText(answer({}, {})).isEmpty());
  CHECK(withSavedVersions({}, answer({}, {})).isEmpty());
  const QJsonObject one = answer({QStringLiteral("lamp.mitcad"), QStringLiteral("parts/shade.mitcad")}, {});
  CHECK(versionsWaitText(one) ==
        QStringLiteral("The saved versions of lamp, shade are not all in MitCad Cloud yet. The project's next upload "
                       "goes on with them."));
  CHECK(versionsLeftOutText(one).isEmpty());
  CHECK(savedVersionsText(one) == versionsWaitText(one));
  const QJsonObject other = answer({QStringLiteral("hook.mitcad")}, {QStringLiteral("base.mitcad")});
  CHECK(versionsLeftOutText(other) ==
        QStringLiteral("MitCad Cloud gets only the newest version of base: the earlier saved versions could not all "
                       "be uploaded."));
  const QJsonObject sum = withSavedVersions(withSavedVersions({}, one), other);
  CHECK(versionsWaitText(sum).contains(QStringLiteral("lamp, shade, hook")));
  CHECK(savedVersionsText(sum) == versionsWaitText(sum) + QLatin1Char(' ') + versionsLeftOutText(sum));
}

int moveProjectTests() {
  failures = 0;
  listing();
  releases();
  savedVersions();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(moveProjectTests);
