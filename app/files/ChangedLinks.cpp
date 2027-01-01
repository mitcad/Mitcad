// SPDX-License-Identifier: MIT
#include "ChangedLinks.hpp"

#include <QDir>
#include <QFileInfo>
#include <QHash>
#include <QJsonArray>
#include <QJsonValue>

namespace mitcad {

LinkStates linkStates(const QJsonObject& answer) {
  LinkStates states;
  states.revision = answer.value(QStringLiteral("revision")).toString();
  for (const QJsonValue& value : answer.value(QStringLiteral("links")).toArray()) {
    const QJsonObject link = value.toObject();
    const QString file = link.value(QStringLiteral("file")).toString();
    if (!file.isEmpty()) {
      states.taken.append(TakenLink{link.value(QStringLiteral("component")).toString(), file,
                                    link.value(QStringLiteral("digest")).toString()});
    }
    if (link.value(QStringLiteral("changed")).toBool() && !file.isEmpty()) {
      QStringList files;
      for (const QJsonValue& changed : link.value(QStringLiteral("changed_files")).toArray()) {
        files << changed.toString();
      }
      if (files.isEmpty()) {
        files << file;
      }
      states.changed.append(ChangedLink{link.value(QStringLiteral("component")).toString(),
                                        link.value(QStringLiteral("path")).toString(), files.first(), files,
                                        QString()});
    }
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("nested")).toArray()) {
    const QJsonObject link = value.toObject();
    const QString file = link.value(QStringLiteral("file")).toString();
    states.nestedFiles << file;
    states.taken.append(TakenLink{link.value(QStringLiteral("component")).toString(), file,
                                  link.value(QStringLiteral("digest")).toString()});
    if (link.value(QStringLiteral("changed")).toBool()) {
      states.changed.append(ChangedLink{link.value(QStringLiteral("component")).toString(), file, file, {file},
                                        link.value(QStringLiteral("linked_in")).toString()});
    }
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("files_below")).toArray()) {
    states.nestedFiles << value.toString();
  }
  states.nestedFiles.removeDuplicates();
  return states;
}

QStringList fileLabels(const QStringList& files, const QString& folder) {
  QHash<QString, int> named;
  for (const QString& file : files) {
    ++named[QFileInfo(file).fileName()];
  }
  QStringList labels;
  for (const QString& file : files) {
    const QString name = QFileInfo(file).fileName();
    labels << (named.value(name) == 1 ? name : QDir::toNativeSeparators(QDir(folder).relativeFilePath(file)));
  }
  return labels;
}

} // namespace mitcad
