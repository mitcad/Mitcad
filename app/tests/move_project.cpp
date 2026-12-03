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

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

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

void counts() {
  using namespace mitcad::moving;
  CHECK(countText(listingOf({QStringLiteral("a.mitcad")})) == QStringLiteral("1 design"));
  CHECK(countText(listingOf({QStringLiteral("a.mitcad"), QStringLiteral("b.mitcad")})) == QStringLiteral("2 designs"));
  CHECK(countText(listingOf({QStringLiteral("parts/a.mitcad")})) == QStringLiteral("1 design in 1 folder"));
  CHECK(countText(listingOf({QStringLiteral("a.mitcad"), QStringLiteral("parts/b.mitcad")})) ==
        QStringLiteral("2 designs in 2 folders"));
  CHECK(countText(listingOf({})) == QStringLiteral("0 designs"));
  CHECK(othersText(listingOf({QStringLiteral("a.mitcad")})).isEmpty());
  CHECK(othersText(listingOf({QStringLiteral("a.mitcad"), QStringLiteral(".gitignore")})) ==
        QStringLiteral("1 other file stays on this computer: only designs are uploaded."));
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

// A folder read as the move reads it: git's and `.mitcad/` left out.
void folder(const QString& root) {
  using namespace mitcad::moving;
  for (const char* path : {"lamp.mitcad", "parts/shade.mitcad", ".gitignore", "parts/.gitkeep", ".mitcad/project.json",
                           ".mitcad/brep/ab/x.zlib", ".git/HEAD", ".git/objects/ab/cdef"}) {
    write(root, QString::fromLatin1(path));
  }
  const Listing listing = listProject(root);
  CHECK(listing.designs == QStringList({QStringLiteral("lamp.mitcad"), QStringLiteral("parts/shade.mitcad")}));
  CHECK(listing.others == QStringList({QStringLiteral(".gitignore"), QStringLiteral("parts/.gitkeep")}));
  CHECK(countText(listing) == QStringLiteral("2 designs in 2 folders"));
}

int moveProjectTests() {
  failures = 0;
  listing();
  counts();
  rows();
  words();
  form();
  QTemporaryDir root;
  if (root.isValid()) {
    folder(root.path());
  }
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(moveProjectTests);
