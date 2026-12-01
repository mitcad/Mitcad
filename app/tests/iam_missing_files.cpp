// SPDX-License-Identifier: MIT
// The missing files of an .iam import (mitcad#2658): the listing's missing
// files as the Missing Files dialog's rows; the folders Search Folder…
// searched, remembered newest first, without repeats, at most eight, and
// removable; a folder searched by name in any case, in its subfolders, the
// first path taken when a name is there twice, hidden folders not searched.
#include "UnitTests.hpp"
#include "files/IamMissingFiles.hpp"

#include <cstdio>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "iam_missing_files.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool touch(const QString& path) {
  QDir().mkpath(QFileInfo(path).absolutePath());
  QFile file(path);
  return file.open(QIODevice::WriteOnly) && file.write("x", 1) == 1;
}

} // namespace

int iamMissingFilesTests() {
  using mitcad::findFilesByName;
  using mitcad::iamMissingFiles;
  using mitcad::iamSearchFolders;
  using mitcad::kMaxIamSearchFolders;
  using mitcad::rememberIamSearchFolder;
  using mitcad::saveIamSearchFolders;

  // The listing's missing files, in its order; the others are no rows.
  const QJsonObject listing{
      {QStringLiteral("file"), QStringLiteral("top.iam")},
      {QStringLiteral("files"),
       QJsonArray{QJsonObject{{QStringLiteral("saved"), QStringLiteral("C:\\Project\\cube.ipt")},
                              {QStringLiteral("name"), QStringLiteral("cube.ipt")},
                              {QStringLiteral("kind"), QStringLiteral("part")},
                              {QStringLiteral("found_by"), QStringLiteral("relative")}},
                  QJsonObject{{QStringLiteral("saved"), QStringLiteral("C:\\Library\\missing.ipt")},
                              {QStringLiteral("name"), QStringLiteral("missing.ipt")},
                              {QStringLiteral("kind"), QStringLiteral("part")},
                              {QStringLiteral("found_by"), QStringLiteral("missing")},
                              {QStringLiteral("occurrences"),
                               QJsonArray{QStringLiteral("missing:1"), QStringLiteral("missing:2")}}},
                  QJsonObject{{QStringLiteral("saved"), QStringLiteral("C:\\Library\\sub.iam")},
                              {QStringLiteral("kind"), QStringLiteral("assembly")},
                              {QStringLiteral("found_by"), QStringLiteral("missing")}}}}};
  const auto missing = iamMissingFiles(listing);
  CHECK(missing.size() == 2);
  if (missing.size() == 2) {
    CHECK(missing[0].saved == QStringLiteral("C:\\Library\\missing.ipt"));
    CHECK(missing[0].name == QStringLiteral("missing.ipt"));
    CHECK(!missing[0].assembly);
    CHECK(missing[0].occurrences == QStringList({QStringLiteral("missing:1"), QStringLiteral("missing:2")}));
    // A row without a name takes the saved path's.
    CHECK(missing[1].name == QStringLiteral("sub.iam"));
    CHECK(missing[1].assembly);
  }

  // The remembered folders: newest first, no repeats, at most eight.
  QTemporaryDir directory;
  QSettings settings(directory.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);
  CHECK(iamSearchFolders(settings).isEmpty());
  rememberIamSearchFolder(settings, QStringLiteral("/data/a"));
  rememberIamSearchFolder(settings, QStringLiteral("/data/b/"));
  rememberIamSearchFolder(settings, QStringLiteral("/data/a"));
  CHECK(iamSearchFolders(settings) == QStringList({QStringLiteral("/data/a"), QStringLiteral("/data/b")}));
  for (int i = 0; i < 12; ++i) {
    rememberIamSearchFolder(settings, QStringLiteral("/data/f%1").arg(i));
  }
  CHECK(iamSearchFolders(settings).size() == kMaxIamSearchFolders);
  CHECK(iamSearchFolders(settings).first() == QStringLiteral("/data/f11"));
  // Kept across a new settings object (a restart); a removal saved.
  {
    QSettings again(directory.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);
    CHECK(iamSearchFolders(again).first() == QStringLiteral("/data/f11"));
  }
  saveIamSearchFolders(settings, {QStringLiteral("/data/f11")});
  CHECK(iamSearchFolders(settings) == QStringList({QStringLiteral("/data/f11")}));
  saveIamSearchFolders(settings, {});
  CHECK(iamSearchFolders(settings).isEmpty());

  // A folder searched by name: any case, in subfolders, the first path of
  // a name there twice, nothing from a hidden folder.
  const QString root = directory.filePath(QStringLiteral("parts"));
  CHECK(touch(root + QStringLiteral("/b/MISSING.ipt")));
  CHECK(touch(root + QStringLiteral("/a/deep/missing.ipt")));
  CHECK(touch(root + QStringLiteral("/.hidden/sub.iam")));
  CHECK(touch(root + QStringLiteral("/other.ipt")));
  const auto found = findFilesByName(root, {QStringLiteral("missing.ipt"), QStringLiteral("sub.iam")});
  CHECK(found.size() == 1);
  CHECK(found.value(QStringLiteral("missing.ipt")) == QDir::cleanPath(root + QStringLiteral("/a/deep/missing.ipt")));
  CHECK(!found.contains(QStringLiteral("sub.iam")));
  CHECK(findFilesByName(root, {}).isEmpty());
  CHECK(findFilesByName(QString(), {QStringLiteral("missing.ipt")}).isEmpty());

  return failures;
}
MITCAD_UNIT_TEST(iamMissingFilesTests);
