// SPDX-License-Identifier: MIT
#include "files/ExportOnSave.hpp"

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QSettings>

#include "files/ExportOnSaveText.hpp"
#include "framework/DesignTags.hpp"
#include "framework/ModelMessages.hpp"
#include "framework/UserText.hpp"

namespace mitcad::export_on_save {
namespace {

constexpr char kGroup[] = "exportOnSave";

// The context of the texts here, as ExportOnSaveText.hpp's.
class Words {
  Q_DECLARE_TR_FUNCTIONS(ExportOnSave)
};

QString key(const QString& design, const QString& name) {
  return QStringLiteral("%1/%2/%3").arg(QLatin1String(kGroup), designSettingsKey(design), name);
}

QString lastKey() { return QStringLiteral("%1/lastFolder").arg(QLatin1String(kGroup)); }

QString text(const QJsonObject& object, const char* name) { return object.value(QLatin1String(name)).toString(); }

// Whether the model keeps this relative folder in a design
// (check_export_folder).
bool keepable(const QString& relative) {
  const QStringList names = relative.split(QLatin1Char('/'));
  for (const QString& name : names) {
    if (name.isEmpty() || name == QLatin1String(".") || name == QLatin1String("..") ||
        name.contains(QLatin1Char(':')) || name.contains(QLatin1Char('\\')) ||
        name.compare(QLatin1String(".git"), Qt::CaseInsensitive) == 0 ||
        name.compare(QLatin1String(".mitcad"), Qt::CaseInsensitive) == 0) {
      return false;
    }
    for (const QChar c : name) {
      if (c.category() == QChar::Other_Control) {
        return false;
      }
    }
  }
  return true;
}

// `folder` below `base`, "" for the same folder; none when it is not
// inside. By what the folders are, not by how they were reached.
std::optional<QString> below(const QString& folder, const QString& base) {
  if (folder.isEmpty() || base.isEmpty()) {
    return std::nullopt;
  }
  const QString inner = QFileInfo(folder).canonicalFilePath();
  const QString outer = QFileInfo(base).canonicalFilePath();
  if (inner.isEmpty() || outer.isEmpty()) {
    return std::nullopt;
  }
  const QString relative = QDir(outer).relativeFilePath(inner);
  if (relative.isEmpty() || relative == QLatin1String(".")) {
    return QString();
  }
  if (QDir::isAbsolutePath(relative) || !keepable(relative)) {
    return std::nullopt;
  }
  return relative;
}

QJsonObject folderIn(const char* where, const QString& path = QString()) {
  QJsonObject folder{{QStringLiteral("in"), QLatin1String(where)}};
  if (!path.isNull()) {
    folder.insert(QStringLiteral("path"), path);
  }
  return folder;
}

// Why a file was not written, in words that fit after "Could not export
// Bracket.step: ".
QString reasonText(const QString& why, const QString& detail) {
  if (why == QLatin1String("folder_not_chosen")) {
    return Words::tr("no folder is chosen for it on this computer");
  }
  if (why == QLatin1String("no_project")) {
    return Words::tr("its folder is in a project, and the design is in none now");
  }
  if (why == QLatin1String("folder_outside")) {
    return Words::tr("the folder the design names is not inside its own folder or its project");
  }
  if (why == QLatin1String("folder_missing")) {
    return Words::tr("its folder is not there");
  }
  if (why == QLatin1String("folder_not_made")) {
    return Words::tr("its folder could not be made");
  }
  if (why == QLatin1String("not_allowed")) {
    return Words::tr("this user may not write there");
  }
  if (why == QLatin1String("disk_full")) {
    return Words::tr("the disk is full");
  }
  if (why == QLatin1String("in_use")) {
    return Words::tr("another program has the file open");
  }
  if (why == QLatin1String("is_folder")) {
    return Words::tr("a folder has its name");
  }
  if (why == QLatin1String("read_only")) {
    return Words::tr("the file is write-protected");
  }
  if (why == QLatin1String("unfinished")) {
    return Words::tr("the file did not come out whole");
  }
  if (why == QLatin1String("export") && !detail.isEmpty()) {
    return modelMessage(userText(detail));
  }
  return Words::tr("the system refused it");
}

// The sentence's end once: a model's message has its own.
QString sentence(const QString& given) {
  return given.endsWith(QLatin1Char('.')) ? given : given + QLatin1Char('.');
}

} // namespace

QString chosenFolder(const QSettings& settings, const QString& design) {
  return design.isEmpty() ? QString() : settings.value(key(design, QStringLiteral("folder"))).toString();
}

void setChosenFolder(QSettings& settings, const QString& design, const QString& folder) {
  if (!folder.isEmpty()) {
    settings.setValue(lastKey(), folder);
  }
  if (design.isEmpty()) {
    return;
  }
  if (folder.isEmpty()) {
    settings.remove(key(design, QStringLiteral("folder")));
  } else {
    settings.setValue(key(design, QStringLiteral("folder")), folder);
  }
}

QString lastFolder(const QSettings& settings) {
  const QString folder = settings.value(lastKey()).toString();
  return !folder.isEmpty() && QFileInfo(folder).isDir() ? folder : QString();
}

QJsonObject writtenFiles(const QSettings& settings, const QString& design) {
  QJsonObject written;
  if (design.isEmpty()) {
    return written;
  }
  for (const QString& format : formats()) {
    const QString path = settings.value(key(design, format + QStringLiteral("/path"))).toString();
    if (path.isEmpty()) {
      continue;
    }
    written.insert(format,
                   QJsonObject{{QStringLiteral("path"), path},
                               {QStringLiteral("sha256"),
                                settings.value(key(design, format + QStringLiteral("/sha256"))).toString()},
                               {QStringLiteral("signature"),
                                settings.value(key(design, format + QStringLiteral("/signature"))).toString()},
                               {QStringLiteral("replace"),
                                settings.value(key(design, format + QStringLiteral("/replace"))).toBool()}});
  }
  return written;
}

void noteWritten(QSettings& settings, const QString& design, const QJsonObject& answer) {
  if (design.isEmpty()) {
    return;
  }
  const QJsonArray files = answer.value(QStringLiteral("files")).toArray();
  for (const QJsonValue& value : files) {
    const QJsonObject file = value.toObject();
    const QString format = text(file, "format");
    if (text(file, "status") != QLatin1String("written") || !formats().contains(format)) {
      continue;
    }
    const QString path = text(file, "path");
    if (settings.value(key(design, format + QStringLiteral("/path"))).toString() != path) {
      settings.remove(key(design, format + QStringLiteral("/replace"))); // that was for another file
    }
    settings.setValue(key(design, format + QStringLiteral("/path")), path);
    settings.setValue(key(design, format + QStringLiteral("/sha256")), text(file, "sha256"));
    settings.setValue(key(design, format + QStringLiteral("/signature")), text(file, "signature"));
  }
}

void allowReplacing(QSettings& settings, const QString& design, const QJsonObject& answer) {
  if (design.isEmpty()) {
    return;
  }
  const QJsonArray files = answer.value(QStringLiteral("files")).toArray();
  for (const QJsonValue& value : files) {
    const QJsonObject file = value.toObject();
    const QString format = text(file, "format");
    if (text(file, "status") != QLatin1String("foreign") || !formats().contains(format)) {
      continue;
    }
    settings.setValue(key(design, format + QStringLiteral("/path")), text(file, "path"));
    settings.setValue(key(design, format + QStringLiteral("/replace")), true);
    settings.remove(key(design, format + QStringLiteral("/sha256")));
    settings.remove(key(design, format + QStringLiteral("/signature")));
  }
}

void forget(QSettings& settings, const QString& design) {
  if (!design.isEmpty()) {
    settings.remove(QStringLiteral("%1/%2").arg(QLatin1String(kGroup), designSettingsKey(design)));
  }
}

FolderPlace placeOf(const QString& folder, const QString& design, const QString& project, bool workingCopy) {
  if (folder.isEmpty()) {
    return {folderIn("computer"), QString()};
  }
  const QString chosen = QDir::cleanPath(QFileInfo(QDir::fromNativeSeparators(folder)).absoluteFilePath());
  if (!workingCopy && !design.isEmpty()) {
    if (const std::optional<QString> own = below(chosen, QFileInfo(design).absolutePath())) {
      return {own->isEmpty() ? folderIn("beside") : folderIn("design", *own), QString()};
    }
    if (const std::optional<QString> inProject = below(chosen, project)) {
      return {folderIn("project", inProject->isEmpty() ? QStringLiteral("") : *inProject), QString()};
    }
  }
  return {folderIn("computer"), chosen};
}

QString folderText(const FolderPlace& place) {
  // The folder chosen here holds, whatever the design says.
  if (!place.chosen.isEmpty()) {
    return QDir::toNativeSeparators(place.chosen);
  }
  const QString where = text(place.folder, "in");
  const QString path = QDir::toNativeSeparators(text(place.folder, "path"));
  if (where == QLatin1String("design")) {
    return Words::tr("%1, in the design's folder").arg(path);
  }
  if (where == QLatin1String("project")) {
    return path.isEmpty() ? Words::tr("The project's folder") : Words::tr("%1, in the project's folder").arg(path);
  }
  if (where == QLatin1String("computer")) {
    return Words::tr("Not chosen on this computer");
  }
  return Words::tr("Beside the design");
}

bool needsFolder(const FolderPlace& place, bool workingCopy) {
  return place.chosen.isEmpty() && (workingCopy || text(place.folder, "in") == QLatin1String("computer"));
}

Outcome outcomeOf(const QJsonObject& answer, const QString& design) {
  Outcome outcome;
  outcome.rolledBack = answer.value(QStringLiteral("rolled_back")).toBool();
  const QString stem = QFileInfo(design).completeBaseName();
  QStringList reasons; // each once
  QStringList details;
  const QJsonArray files = answer.value(QStringLiteral("files")).toArray();
  for (const QJsonValue& value : files) {
    const QJsonObject file = value.toObject();
    const QString status = text(file, "status");
    const QString path = QDir::toNativeSeparators(text(file, "path"));
    const QString name = stem + QLatin1Char('.') + text(file, "format");
    if (status == QLatin1String("written")) {
      outcome.written << name;
    } else if (status == QLatin1String("foreign")) {
      outcome.foreign << name;
      details << Words::tr("%1: MitCad did not write the file that is there for this design.").arg(path);
    } else if (status == QLatin1String("failed")) {
      outcome.failed << name;
      const QString why = text(file, "why");
      const QString detail = text(file, "detail");
      outcome.folderWanted = outcome.folderWanted || why == QLatin1String("folder_not_chosen");
      const QString reason = reasonText(why, detail);
      if (!reasons.contains(reason)) {
        reasons << reason;
      }
      details << QStringLiteral("%1: %2").arg(path.isEmpty() ? name : path, sentence(reason));
      if (why != QLatin1String("export") && !detail.isEmpty()) {
        details << Words::tr("The system says: %1").arg(detail);
      }
    }
  }
  outcome.details = details.join(QLatin1Char('\n'));
  const QString comma = QStringLiteral(", ");
  QStringList sentences;
  if (!outcome.foreign.isEmpty()) {
    sentences << (outcome.foreign.size() == 1
                      ? Words::tr("%1 was there before and is not from this design. Replace it on each save?")
                      : Words::tr("%1 were there before and are not from this design. Replace them on each save?"))
                     .arg(outcome.foreign.join(comma));
  }
  if (!outcome.failed.isEmpty()) {
    sentences << (reasons.size() == 1
                      ? Words::tr("Could not export %1: %2").arg(outcome.failed.join(comma), sentence(reasons.first()))
                      : Words::tr("Could not export %1.").arg(outcome.failed.join(comma)));
  }
  if (!outcome.written.isEmpty()) {
    sentences << Words::tr("Exported %1.").arg(outcome.written.join(comma));
    if (outcome.rolledBack) {
      sentences << Words::tr("The timeline is rolled back: the export has only what the design shows now.");
    }
  }
  outcome.text = sentences.join(QLatin1Char(' '));
  return outcome;
}

QJsonObject folderNotChosen(const QStringList& formats) {
  QJsonArray files;
  for (const QString& format : formats) {
    files.append(QJsonObject{{QStringLiteral("format"), format},
                             {QStringLiteral("status"), QStringLiteral("failed")},
                             {QStringLiteral("why"), QStringLiteral("folder_not_chosen")},
                             {QStringLiteral("detail"), QString()}});
  }
  return {{QStringLiteral("files"), files}, {QStringLiteral("rolled_back"), false}};
}

} // namespace mitcad::export_on_save
