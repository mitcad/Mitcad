// SPDX-License-Identifier: MIT
#pragma once

#include <QHash>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

// The linked designs that are out of date (mitcad#8096): what the window
// reads of the model's `links` query.

// A component whose linked file, or one that its design links in turn, is not
// the design it shows.
struct ChangedLink {
  QString component; // its uid
  QString path;      // as this design saves the link; of a nested one, its file
  QString file;      // the first of `files`
  QStringList files; // those that changed, absolute (mitcad#8206)
  // Of a component inside a linked design that links the file itself: the
  // uid of that linked design here. Empty for a design linked here.
  QString linkedIn;
};

// A component linked from a file, here or in a linked design, and the
// design it took from it.
struct TakenLink {
  QString component; // its uid
  QString file;      // absolute
  QString digest;
};

struct LinkStates {
  // Which links the answer is of: the query with it as `since` reads no
  // file while they record the same.
  QString revision;
  QVector<ChangedLink> changed;
  // The files the linked designs link in turn, at any depth, to be watched
  // too.
  QStringList nestedFiles;
  QVector<TakenLink> taken;
  // The milestones whose content they took (mitcad#8118), by component; put
  // in by the window, which asks the version history.
  QHash<QString, QString> milestones;
};
LinkStates linkStates(const QJsonObject& answer);

// The files by their names, those of one name by their paths from `folder`.
QStringList fileLabels(const QStringList& files, const QString& folder);

} // namespace mitcad
