// SPDX-License-Identifier: MIT
// Move Project to MitCad Cloud… (mitcad#2467), the parts in Qt Core: a
// local project's designs listed with their folders and counted, its other
// files (`.gitignore`, `.gitattributes`, `.gitkeep`, notes) named as
// staying, git's and the project's own `.mitcad/` folder left out; the
// title, the refusal of a project without a design, the git remote's note
// and where the project went, all in words without an id or a path beyond
// the project's own name and its designs' folders.
#include "UnitTests.hpp"
#include "cloud/MoveProject.hpp"
#include "cloud/SpaceData.hpp"

#include <cstdio>
#include <initializer_list>
#include <QVector>

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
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

void write(const QString& root, const QString& path) {
  const QString full = QDir(root).filePath(path);
  QDir().mkpath(QFileInfo(full).absolutePath());
  QFile file(full);
  if (file.open(QIODevice::WriteOnly)) {
    file.write("{}");
  }
}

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

#ifdef MITCAD_TEST_TRANSLATIONS_DIR
// `text` of `listing` in the build's catalogue of `language`.
QString worded(const char* language, QString (*text)(const mitcad::moving::Listing&),
               const mitcad::moving::Listing& listing) {
  QTranslator catalogue;
  CHECK(catalogue.load(QDir(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR))
                           .filePath(QStringLiteral("mitcad_%1.qm").arg(QLatin1String(language)))));
  CHECK(QCoreApplication::installTranslator(&catalogue));
  const QString words = text(listing);
  QCoreApplication::removeTranslator(&catalogue);
  return words;
}

// A project of `count` designs, all at its top or each in a folder of its
// own, and `count` other files.
mitcad::moving::Listing project(int count, bool folders) {
  QStringList paths;
  for (int i = 1; i <= count; ++i) {
    paths << (folders ? QStringLiteral("part%1/leg.mitcad") : QStringLiteral("leg%1.mitcad")).arg(i)
          << QStringLiteral("notes%1.txt").arg(i);
  }
  return mitcad::moving::listingOf(paths);
}
#endif

// The counts in the plural forms of the catalogues (mitcad#6680): English
// has two, Polish three.
void counts() {
  using namespace mitcad::moving;
  CHECK(countText(listingOf({})) == QStringLiteral("0 designs"));
  CHECK(othersText(listingOf({QStringLiteral("a.mitcad")})).isEmpty());
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  const struct {
    const char* language;
    int count;
    const char* designs;
    const char* inFolders;
    const char* others;
  } cases[] = {
      {"en", 1, "1 design", "1 design in 1 folder",
       "1 other file stays on this computer: only designs are uploaded."},
      {"en", 2, "2 designs", "2 designs in 2 folders",
       "2 other files stay on this computer: only designs are uploaded."},
      {"pl", 1, "1 model", "1 model w 1 folderze",
       "1 inny plik pozostaje na tym komputerze: przesyłane są tylko modele."},
      {"pl", 2, "2 modele", "2 modele w 2 folderach",
       "2 inne pliki pozostają na tym komputerze: przesyłane są tylko modele."},
      {"pl", 5, "5 modeli", "5 modeli w 5 folderach",
       "5 innych plików pozostaje na tym komputerze: przesyłane są tylko modele."},
  };
  for (const auto& expected : cases) {
    const Listing top = project(expected.count, false);
    const Listing folders = project(expected.count, true);
    CHECK(worded(expected.language, countText, top) == QString::fromUtf8(expected.designs));
    CHECK(worded(expected.language, countText, folders) == QString::fromUtf8(expected.inFolders));
    CHECK(worded(expected.language, othersText, top) == QString::fromUtf8(expected.others));
  }
#endif
}

void rows() {
  using namespace mitcad::moving;
  CHECK(designLine(QStringLiteral("lamp.mitcad")) == QStringLiteral("lamp.mitcad"));
  CHECK(designLine(QStringLiteral("parts/shade.mitcad")) == QStringLiteral("shade.mitcad — in parts"));
  CHECK(designLine(QStringLiteral("parts/arms/arm.mitcad")) == QStringLiteral("arm.mitcad — in parts › arms"));
}

void words() {
  using namespace mitcad::moving;
  CHECK(titleText(QStringLiteral("Lamp")) == QStringLiteral("Move the project “Lamp” to MitCad Cloud"));
  CHECK(noDesignsText(QStringLiteral("Lamp")) ==
        QStringLiteral("“Lamp” has no designs to move: only designs go to MitCad Cloud."));
  CHECK(remoteText(QStringLiteral("github.com"), true) ==
        QStringLiteral("Its versions are also on github.com: the copy in MitCad Cloud is public."));
  CHECK(remoteText(QStringLiteral("github.com"), false).contains(QStringLiteral("private to the organization")));
  CHECK(remoteText(QString(), true).contains(QStringLiteral("a git remote")));
  CHECK(whereText(QStringLiteral("My public projects"), true) ==
        QStringLiteral("In My public projects as a draft: public from its first save; Publish lists it in the "
                       "gallery."));
  CHECK(whereText(QStringLiteral("Example Machines › Drivetrain"), false) ==
        QStringLiteral("In Example Machines › Drivetrain: private to the organization."));
  CHECK(whereText(QStringLiteral("My public projects › Chair"), true, 3).contains(QStringLiteral("as drafts")));
  const QString moved = movedText(QStringLiteral("Lamp"), QStringLiteral("My public projects › Garden"), true);
  CHECK(moved.startsWith(QStringLiteral("“Lamp” moved to MitCad Cloud. In My public projects › Garden as a draft")));
  // The project's page, as the Start page's View on the Web opens it.
  CHECK(projectPage(QStringLiteral("p1")) == QStringLiteral("/p/p1"));
  CHECK(projectPage(QString()).isEmpty());
}

// The Start page's add card in its move form (mitcad#2486): its choices'
// words, one project or a project per folder with their counts, and the
// notice after a move as a project per folder.
void form() {
  using namespace mitcad::moving;
  CHECK(newestText() == QStringLiteral("The newest version of each design"));
  CHECK(historyText() == QStringLiteral("All saved history (every saved version, oldest first)"));
  CHECK(noHistoryText() == QStringLiteral("This project keeps no versions on this computer."));
  CHECK(staysText() ==
        QStringLiteral("The local folder stays as it is; MitCad works in the MitCad Cloud copy from now on."));
  QVector<mitcad::spaces::Part> parts;
  const auto add = [&parts](const char* part, const char* name, int designs) {
    mitcad::spaces::Part entry;
    entry.part = QString::fromLatin1(part);
    entry.name = QString::fromLatin1(name);
    entry.designs = designs;
    parts << entry;
  };
  add("legs", "legs", 2);
  add("top", "top", 1);
  add("seat", "seat", 3);
  add("back", "back", 1);
  add("/", "Chair", 2);
  CHECK(topFolders(parts) == 4);
  CHECK(topFolders({}) == 0);
  CHECK(oneProjectText(QStringLiteral("Chair"), 4)
            .startsWith(QStringLiteral("Chair with its 4 folders is one project")));
  CHECK(perFolderText(QStringLiteral("Chair"), 4) ==
        QStringLiteral("A folder Chair with one project for each of its 4 top-level folders"));
  // The first three parts, then how many more.
  const QStringList lines = partsText(parts).split(QLatin1Char('\n'));
  CHECK(lines.size() == 4);
  CHECK(lines.first() == QStringLiteral("legs: 2 designs"));
  CHECK(lines.last() == QStringLiteral("and 2 more projects"));
  // After a move as a project per folder: the folder named after the
  // project, in the group and folder chosen.
  CHECK(movedFolderText(QStringLiteral("Chair"), QStringLiteral("My public projects"), true, 5) ==
        QStringLiteral("“Chair” is in MitCad Cloud as a folder with 5 projects. In My public projects › Chair as "
                       "drafts: public from their first save; Publish lists each in the gallery."));
  CHECK(movedFolderText(QStringLiteral("Chair"), QStringLiteral("Example Machines"), false, 2)
            .endsWith(QStringLiteral("In Example Machines › Chair: private to the organization.")));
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

// A folder read as the move reads it: git's and `.mitcad/` left out, the
// releases marked in it counted.
void folder(const QString& root) {
  using namespace mitcad::moving;
  for (const char* path : {"lamp.mitcad", "parts/shade.mitcad", ".gitignore", "parts/.gitkeep", ".mitcad/project.json",
                           ".mitcad/brep/ab/x.zlib", ".mitcad/releases/0123456789ab.json", ".git/HEAD",
                           ".git/objects/ab/cdef"}) {
    write(root, QString::fromLatin1(path));
  }
  const Listing listing = listProject(root);
  CHECK(listing.designs == QStringList({QStringLiteral("lamp.mitcad"), QStringLiteral("parts/shade.mitcad")}));
  CHECK(listing.others == QStringList({QStringLiteral(".gitignore"), QStringLiteral("parts/.gitkeep")}));
  CHECK(countText(listing) == QStringLiteral("2 designs in 2 folders"));
  CHECK(listing.releases == 1);
}

int moveProjectTests() {
  failures = 0;
  listing();
  releases();
  counts();
  rows();
  words();
  form();
  savedVersions();
  QTemporaryDir root;
  CHECK(root.isValid());
  if (root.isValid()) {
    folder(root.path());
  }
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(moveProjectTests);
