// SPDX-License-Identifier: MIT
#pragma once

#include <QHash>
#include <QJsonObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

// The missing files of an .iam import (mitcad#2658), plain Qt Core
// (app.unit): the rows of the Missing Files dialog, the folders it searched
// that the next import searches first, and the search of a folder by name.

// A referenced file of an assembly that the import does not find (a file
// of the import_iam listing, `list_files`, whose `found_by` is missing).
struct IamMissingFile {
  QString saved;           // its path as the assembly saved it
  QString name;            // its file name
  bool assembly = false;   // a sub-assembly (.iam), else a part
  QStringList occurrences; // the occurrences that use it, by path name
};

// The files of a listing that are missing, in the listing's order.
QVector<IamMissingFile> iamMissingFiles(const QJsonObject& listing);

// The paths of the files a result's `files` says are missing (an
// assembly's import report, locate_missing_file's answer), for Copy File
// Path (mitcad#7827): as the assembly saved them, a relative one from
// `folder`, where the assembly's file is.
QStringList missingFilePaths(const QJsonObject& result, const QString& folder);

// The folders searched for missing files that are remembered (Search
// Folder… of the Missing Files dialog; Preferences › Assembly lists them,
// settings import/iamSearchFolders), the one searched last first, at most
// kMaxIamSearchFolders. The import searches them (its `search_paths`)
// after the assembly's own folder tree.
constexpr int kMaxIamSearchFolders = 8;
QStringList iamSearchFolders(const QSettings& settings);
void saveIamSearchFolders(QSettings& settings, const QStringList& folders);
// `folder` remembered first; the oldest beyond the limit forgotten.
void rememberIamSearchFolder(QSettings& settings, const QString& folder);

// The files of `folder` and its subfolders whose names are among `names`
// (in any case): for each name found (lower case), the first such file in
// the order of their paths. Hidden files and folders, and those whose
// names start with a dot, are not searched; the search stops after
// kMaxSearchedEntries entries.
constexpr int kMaxSearchedEntries = 500000;
QHash<QString, QString> findFilesByName(const QString& folder, const QStringList& names);
// All of them, in the order of their paths.
QHash<QString, QStringList> filesByName(const QString& folder, const QStringList& names);

} // namespace mitcad
