// SPDX-License-Identifier: MIT
// Recover of a damaged DXF or DWG file (mitcad#5229; see
// DraftRecoverReport.hpp). Plain Qt Core, read by the unit test
// draft_recover_report.
#include "DraftRecoverReport.hpp"

#include <QCoreApplication>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonValue>
#include <QSet>
#include <QStringList>

namespace mitcad::drawings {
namespace {

QSet<QString>& marked() {
  static QSet<QString> paths;
  return paths;
}

QString key(const QString& path) { return QFileInfo(path).absoluteFilePath(); }


// A repair of the model's `recovered.repairs` in words: its kind with its
// count; the model's own words for a kind this app does not know.
QString repairWords(const QString& kind, int n, const QString& text) {
  if (kind == QLatin1String("lines_skipped")) {
    return QCoreApplication::translate("DraftRecover", "%n unreadable line(s) skipped", nullptr, n);
  }
  if (kind == QLatin1String("sections_closed")) {
    return QCoreApplication::translate("DraftRecover", "%n section(s) closed where they broke off", nullptr, n);
  }
  if (kind == QLatin1String("tables_closed")) {
    return QCoreApplication::translate("DraftRecover", "%n table(s) closed where they broke off", nullptr, n);
  }
  if (kind == QLatin1String("blocks_closed")) {
    return QCoreApplication::translate("DraftRecover", "%n block definition(s) closed where they broke off", nullptr, n);
  }
  if (kind == QLatin1String("entries_cut")) {
    return QCoreApplication::translate("DraftRecover", "%n entry(s) cut short by the end of the file left out", nullptr, n);
  }
  if (kind == QLatin1String("groups_left_out")) {
    return QCoreApplication::translate("DraftRecover", "%n group(s) outside any section left out", nullptr, n);
  }
  if (kind == QLatin1String("sections_made")) {
    return QCoreApplication::translate("DraftRecover", "%n missing section(s) made", nullptr, n);
  }
  if (kind == QLatin1String("end_made")) {
    return QCoreApplication::translate("DraftRecover", "the missing end of the file made");
  }
  if (kind == QLatin1String("cut_short")) {
    return QCoreApplication::translate("DraftRecover", "the file is cut short: read up to its end");
  }
  if (kind == QLatin1String("pages_scanned")) {
    return QCoreApplication::translate("DraftRecover", "the file's page maps were lost: its pages were found by a search");
  }
  if (kind == QLatin1String("pages_skipped")) {
    return QCoreApplication::translate("DraftRecover", "%n damaged page(s) skipped", nullptr, n);
  }
  if (kind == QLatin1String("pages_cut")) {
    return QCoreApplication::translate("DraftRecover", "%n page(s) read only in part", nullptr, n);
  }
  if (kind == QLatin1String("checksums_failed")) {
    return QCoreApplication::translate("DraftRecover", "%n page(s) whose checksum fails read as far as they decode", nullptr, n);
  }
  if (kind == QLatin1String("sections_cut")) {
    return QCoreApplication::translate("DraftRecover", "%n section(s) cut short read up to the end of the file", nullptr, n);
  }
  if (kind == QLatin1String("sections_missing")) {
    return QCoreApplication::translate("DraftRecover", "%n section(s) not found", nullptr, n);
  }
  if (kind == QLatin1String("map_runs_damaged")) {
    return QCoreApplication::translate("DraftRecover", "%n damaged part(s) of the object map read up to the damage", nullptr, n);
  }
  if (kind == QLatin1String("map_entries_skipped")) {
    return QCoreApplication::translate("DraftRecover", "%n entry(s) of the object map skipped", nullptr, n);
  }
  if (kind == QLatin1String("objects_damaged")) {
    return QCoreApplication::translate("DraftRecover", "%n damaged object(s) left out", nullptr, n);
  }
  if (kind == QLatin1String("objects_found")) {
    return QCoreApplication::translate("DraftRecover", "%n object(s) the object map lost found again", nullptr, n);
  }
  if (kind == QLatin1String("objects_not_read")) {
    return QCoreApplication::translate("DraftRecover", "%n object(s) that could not be read left out", nullptr, n);
  }
  return text;
}

} // namespace

bool isDraftRecoverable(const QString& path) {
  const QString suffix = QFileInfo(path).suffix();
  return suffix.compare(QLatin1String("dxf"), Qt::CaseInsensitive) == 0 ||
         suffix.compare(QLatin1String("dwg"), Qt::CaseInsensitive) == 0;
}

void markDraftRecover(const QString& path) { marked().insert(key(path)); }

bool takeDraftRecover(const QString& path) { return marked().remove(key(path)); }

QString draftRecoverMessage(const QString& file, const QJsonObject& recovered) {
  QStringList repairs;
  for (const QJsonValue& value : recovered.value(QStringLiteral("repairs")).toArray()) {
    const QJsonObject repair = value.toObject();
    repairs << repairWords(repair.value(QStringLiteral("kind")).toString(),
                           repair.value(QStringLiteral("count")).toInt(),
                           repair.value(QStringLiteral("text")).toString());
  }
  const int entities = recovered.value(QStringLiteral("entities")).toInt();
  const QString read = QCoreApplication::translate("DraftRecover", "Recovered %n entity(s) of %1", nullptr, entities).arg(file);
  const QString mended = repairs.isEmpty() ? QCoreApplication::translate("DraftRecover", "nothing was found damaged") : repairs.join(QStringLiteral(", "));
  const QJsonObject audit = recovered.value(QStringLiteral("audit")).toObject();
  const int defects = audit.value(QStringLiteral("count")).toInt();
  const QString audited =
      defects == 0 ? QCoreApplication::translate("DraftRecover", "Audit found no defects.") : QCoreApplication::translate("DraftRecover", "Audit found and fixed %n defect(s).", nullptr, defects);
  return QStringLiteral("%1: %2. %3").arg(read, mended, audited);
}

QString draftRecoverLog(const QString& file, const QJsonObject& recovered) {
  return QStringLiteral("Recovered %1: %2")
      .arg(file, recovered.value(QStringLiteral("summary")).toString());
}

} // namespace mitcad::drawings
