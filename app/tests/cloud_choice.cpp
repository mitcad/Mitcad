// SPDX-License-Identifier: MIT
// The choice for a held save of a MitCad Cloud project (mitcad#6664): a
// design can be saved as a second file, the project's own file cannot, so
// that is not offered; the text afterwards names the new file, or the folder
// that keeps the user's version. The core's side (can_save_copy, what was
// done) is core/cloud/src/tests/releases_6480.rs.
#include "UnitTests.hpp"
#include "cloud/CloudChoice.hpp"

#include <cstdio>

#include <QDir>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cloud_choice.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// A held save as the core's status lists it.
QJsonObject held(const QString& path, const QString& state, bool second) {
  return {{QStringLiteral("path"), path},
          {QStringLiteral("state"), state},
          {QStringLiteral("first_saved"), 1700000000},
          {QStringLiteral("can_save_copy"), second},
          {QStringLiteral("newer"), QJsonObject{{QStringLiteral("author_name"), QStringLiteral("Ben Example")},
                                                {QStringLiteral("created_at"), QStringLiteral("2026-12-01T10:00:00Z")}}}};
}

QStringList offered(const QJsonObject& waiting) {
  QStringList ids;
  for (const mitcad::HeldChoice::Option& option : mitcad::heldChoice(waiting).options) {
    ids << option.id;
  }
  return ids;
}

const QString kConflict = QStringLiteral("conflict");
const QString kGone = QStringLiteral("gone");
const QString kForbidden = QStringLiteral("forbidden");
const QString kKeepMine = QStringLiteral("keep_mine");
const QString kTakeTheirs = QStringLiteral("take_theirs");
const QString kSaveCopy = QStringLiteral("save_copy");
const QString kKeepLocal = QStringLiteral("keep_local");

void designs() {
  const QString design = QStringLiteral("parts/shade.mitcad");
  CHECK(offered(held(design, kConflict, true)) == QStringList({kKeepMine, kTakeTheirs, kSaveCopy}));
  CHECK(offered(held(design, kGone, true)) == QStringList({kSaveCopy, kKeepLocal}));
  CHECK(offered(held(design, kForbidden, true)) == QStringList({kSaveCopy, kKeepLocal}));
  const mitcad::HeldChoice choice = mitcad::heldChoice(held(design, kConflict, true));
  CHECK(choice.heading.startsWith(QStringLiteral("shade was saved by Ben Example at ")));
  CHECK(choice.options.last().text == QStringLiteral("Save mine as a new file “shade (mine)”"));
}

// The project's own file: only what is done.
void projectFile() {
  const QString marker = QStringLiteral(".mitcad/project.json");
  CHECK(offered(held(marker, kConflict, false)) == QStringList({kKeepMine, kTakeTheirs}));
  CHECK(offered(held(marker, kGone, false)) == QStringList{kKeepLocal});
  CHECK(offered(held(marker, kForbidden, false)) == QStringList{kKeepLocal});
  for (const QString& state : {kConflict, kGone, kForbidden}) {
    const mitcad::HeldChoice choice = mitcad::heldChoice(held(marker, state, false));
    CHECK(!choice.words.isEmpty());
    CHECK(!choice.words.contains(QStringLiteral("new file")));
    for (const mitcad::HeldChoice::Option& option : choice.options) {
      CHECK(!option.text.contains(QStringLiteral("new file")));
    }
  }
}

void afterwards() {
  const QString root = QDir::cleanPath(QDir::tempPath() + QStringLiteral("/Lamp"));
  const auto resolved = [](const QString& choice, const QString& copy) {
    return QJsonObject{{QStringLiteral("choice"), choice}, {QStringLiteral("copy"), copy}};
  };
  // Uploads as the newest version: nothing is kept beside it.
  CHECK(mitcad::resolvedText(QJsonObject{{QStringLiteral("choice"), kKeepMine}}, root).isEmpty());
  CHECK(mitcad::resolvedText(resolved(kSaveCopy, QStringLiteral("parts/shade (mine).mitcad")), root) ==
        QStringLiteral("Your changes are saved as shade (mine).mitcad."));
  // The project's own file: the folder that holds the copy.
  const QString folder = QDir::toNativeSeparators(root + QStringLiteral("/.mitcad/local/cloud-copies"));
  for (const QString& choice : {kTakeTheirs, kKeepLocal}) {
    CHECK(mitcad::resolvedText(resolved(choice, QStringLiteral(".mitcad/local/cloud-copies/project 1700000000.json")),
                               root) ==
          QStringLiteral("Your version is kept on this computer in the project's folder %1.").arg(folder));
  }
}

// The open design is read again only when its file is the service's now: not
// after "keep mine", nor when a later save stands there (mitcad#6838).
void replacedFile() {
  const QJsonObject kept{{QStringLiteral("choice"), kTakeTheirs},
                         {QStringLiteral("copy"), QStringLiteral(".mitcad/local/cloud-copies/shade 1700000000.mitcad")},
                         {QStringLiteral("saved_again"), false}};
  CHECK(mitcad::fileReplaced(kept));
  QJsonObject savedAgain = kept;
  savedAgain.insert(QStringLiteral("saved_again"), true);
  CHECK(!mitcad::fileReplaced(savedAgain));
  CHECK(!mitcad::fileReplaced(QJsonObject{{QStringLiteral("choice"), kKeepMine},
                                          {QStringLiteral("copy"), QJsonValue()},
                                          {QStringLiteral("saved_again"), false}}));
}

int cloudChoiceTests() {
  failures = 0;
  designs();
  projectFile();
  afterwards();
  replacedFile();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(cloudChoiceTests);
