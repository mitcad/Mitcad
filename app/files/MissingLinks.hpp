// SPDX-License-Identifier: MIT
#pragma once

#include <QHash>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

// Linked designs whose file is not there (mitcad#7826,
// app/command-notes/missing-linked-files.md), plain Qt Core (app.unit).

// A linked component whose file is not there (an entry of the model's
// `missing_links` query).
struct MissingLink {
  QString component; // its uid
  QString name;
  QString path;       // the link's path as the design saves it
  QString file;       // the file it names, absolute
  QStringList usedBy; // the linked designs' files that link it too
};

// The entries of a `missing_links` answer, in its order.
QVector<MissingLink> missingLinks(const QJsonObject& answer);

// The nearest folder of a file's path that is there, where a file dialog
// for it starts; empty when none is.
QString nearestFolder(const QString& file);

// The files of a file dialog for a file named `name`: those with its
// ending, in both spellings.
QString sameEndingPatterns(const QString& name);

// Where the files `missing` (absolute paths) are now in `folder` and its
// subfolders, by their names (in any case): each one found, by its missing
// path. Of several files of one name the one whose folders are called most
// like the missing file's, from the file upwards; among equals the first in
// the order of the paths.
QHash<QString, QString> findMovedFiles(const QString& folder, const QStringList& missing);

} // namespace mitcad
