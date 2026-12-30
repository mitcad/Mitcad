// SPDX-License-Identifier: MIT
// Linked files that are not where the links say (mitcad#7826): Search a
// Folder… finds each by its name, of several of one name the one whose
// folders are called as the missing one's were, and the file dialog starts
// in the nearest folder that is there.
#include "UnitTests.hpp"
#include "files/MissingLinks.hpp"

#include <cstdio>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "missing_links.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int missingLinksFailures() {
  failures = 0;
  const QTemporaryDir folder;
  CHECK(folder.isValid());
  const QDir root(folder.path());
  // The folder parts renamed to stock, with a pin of another assembly
  // before it in the order of the paths.
  for (const char* name : {"archive/bolts/pin.mitcad", "stock/pins/pin.mitcad", "stock/Plate.mitcad"}) {
    const QString path = root.filePath(QString::fromLatin1(name));
    CHECK(root.mkpath(QFileInfo(path).path()));
    QFile file(path);
    CHECK(file.open(QIODevice::WriteOnly));
  }
  const QString pin = root.filePath(QStringLiteral("parts/pins/pin.mitcad"));
  const QString plate = root.filePath(QStringLiteral("parts/plate.mitcad"));
  const QString nut = root.filePath(QStringLiteral("parts/nut.mitcad"));
  const QHash<QString, QString> found = mitcad::findMovedFiles(folder.path(), {pin, plate, nut});
  CHECK(found.size() == 2);
  CHECK(found.value(pin) == root.filePath(QStringLiteral("stock/pins/pin.mitcad")));
  CHECK(found.value(plate) == root.filePath(QStringLiteral("stock/Plate.mitcad")));

  CHECK(QDir(mitcad::nearestFolder(pin)) == root);
  CHECK(QDir(mitcad::nearestFolder(root.filePath(QStringLiteral("stock/pins/old.mitcad")))) ==
        QDir(root.filePath(QStringLiteral("stock/pins"))));
  return failures;
}

MITCAD_UNIT_TEST(missingLinksFailures);
