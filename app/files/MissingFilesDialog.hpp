// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include "IamMissingFiles.hpp"

class QWidget;

namespace mitcad {

// What the Missing Files dialog decided (mitcad#2658).
struct MissingFilesChoice {
  // The files chosen with Browse…: by the saved path, the file (import_iam's
  // `files`).
  QJsonObject files;
  // The folders Search Folder… searched, the last first (import_iam's
  // `search_paths`, before the remembered ones); each is remembered.
  QStringList searchFolders;
  // The saved paths of the rows skipped or left missing: not asked again.
  QStringList left;
  // A file chosen or found is an assembly: its own files are listed next.
  bool assemblyFound = false;
};

// The Missing Files dialog of an .iam import (mitcad#2658), before the
// import builds the design: a row per referenced file the import does not
// find (its name, the path the assembly saved, the occurrences that use
// it, what is decided), each with Browse… (a file chosen, which may have
// another name) and Skip (an empty component, as without the dialog);
// Search Folder… looks for every row without a file (missing or skipped)
// by name in a folder and its subfolders. Import goes on with what is decided; Cancel (None)
// cancels the import. `folder`: where Browse… and Search Folder… start.
std::optional<MissingFilesChoice> askMissingFiles(QWidget* parent, const QString& assembly,
                                                  const QVector<IamMissingFile>& files, const QString& folder);

} // namespace mitcad
