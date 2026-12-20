// SPDX-License-Identifier: MIT
// A drawing's shape font substitutions as one report (mitcad#4903; see
// DraftFonts.hpp). Apart from DraftFonts.cpp's font resolver, so that the
// unit test draft_fonts needs no font files of Preferences.
#include "DraftFonts.hpp"

#include <QCoreApplication>
#include <QDir>
#include <QJsonArray>
#include <QJsonValue>
#include <QStandardPaths>

namespace mitcad::drawings {
namespace {

// The font as the drawing names it, with the styles naming it.
QString fontWithStyles(const QJsonObject& entry) {
  const QString font = entry.value(QStringLiteral("font")).toString();
  if (entry.value(QStringLiteral("role")).toString() == QStringLiteral("shapes")) {
    return QCoreApplication::translate("DraftFonts", "%1 (shapes of line types)").arg(font);
  }
  QStringList styles;
  for (const QJsonValue& style : entry.value(QStringLiteral("styles")).toArray()) {
    styles << style.toString();
  }
  if (styles.isEmpty()) {
    return font;
  }
  const QString names = styles.join(QStringLiteral(", "));
  return styles.size() == 1 ? QCoreApplication::translate("DraftFonts", "%1 (text style %2)").arg(font, names)
                            : QCoreApplication::translate("DraftFonts", "%1 (text styles %2)").arg(font, names);
}

// One font's line: what it is drawn with and why, or what is not drawn.
QString fontLine(const QJsonObject& entry) {
  const QString font = fontWithStyles(entry);
  const QString by = entry.value(QStringLiteral("by")).toString();
  const QString used = entry.value(QStringLiteral("used")).toString();
  QString line;
  if (by == QStringLiteral("map")) {
    line = QCoreApplication::translate("DraftFonts", "%1: drawn with %2, as the font map says.").arg(font, used);
  } else if (by == QStringLiteral("table")) {
    line = QCoreApplication::translate("DraftFonts", "%1: drawn with %2, a font of its family.").arg(font, used);
  } else if (by == QStringLiteral("default")) {
    line = QCoreApplication::translate("DraftFonts", "%1: drawn with %2, the default font.").arg(font, used);
  } else if (entry.value(QStringLiteral("role")).toString() == QStringLiteral("big")) {
    line = QCoreApplication::translate("DraftFonts", "%1: not found; its Asian characters are not drawn.").arg(font);
  } else {
    line = QCoreApplication::translate("DraftFonts", "%1: not found; the shapes of its line types are not drawn.")
               .arg(font);
  }
  const QString unreadable = entry.value(QStringLiteral("unreadable")).toString();
  if (!unreadable.isEmpty()) {
    line += QLatin1Char(' ') +
            QCoreApplication::translate("DraftFonts", "Its file could not be read: %1.").arg(unreadable);
  }
  return line;
}

} // namespace

QStringList draftFontFolders() {
  QStringList folders{
      QDir(QStandardPaths::writableLocation(QStandardPaths::AppConfigLocation)).filePath(QStringLiteral("fonts"))};
  const QString given = qEnvironmentVariable("MITCAD_DRAFTING_FONTS");
  for (const QString& folder : given.split(QDir::listSeparator(), Qt::SkipEmptyParts)) {
    if (!folder.trimmed().isEmpty()) {
      folders << folder.trimmed();
    }
  }
  return folders;
}

QString draftFontMapPath() {
  const QString given = qEnvironmentVariable("MITCAD_DRAFTING_FONT_MAP");
  if (!given.isEmpty()) {
    return given;
  }
  return QDir(QStandardPaths::writableLocation(QStandardPaths::AppConfigLocation))
      .filePath(QStringLiteral("drafting-fonts.txt"));
}

DraftFontReport draftFontReport(const QJsonObject& answer) {
  DraftFontReport report;
  const int substituted = answer.value(QStringLiteral("substituted")).toInt();
  if (substituted <= 0) {
    return report;
  }
  const int missing = answer.value(QStringLiteral("missing")).toInt();
  report.message =
      missing == 0
          ? QCoreApplication::translate("DraftFonts", "%n font(s) of the drawing substituted.", nullptr, substituted)
          : QCoreApplication::translate("DraftFonts", "%n font(s) of the drawing substituted or not found.", nullptr,
                                        substituted);
  QStringList drawnWith;
  QStringList notDrawn;
  for (const QJsonValue& value : answer.value(QStringLiteral("substitutions")).toArray()) {
    const QJsonObject entry = value.toObject();
    const QString line = fontLine(entry);
    if (entry.value(QStringLiteral("by")).toString() == QStringLiteral("missing")) {
      notDrawn << line;
    } else {
      drawnWith << line;
    }
    report.logLines << QStringLiteral("Drafting font substituted: %1").arg(line);
  }
  QStringList folders;
  for (const QJsonValue& folder : answer.value(QStringLiteral("folders")).toArray()) {
    folders << QDir::toNativeSeparators(folder.toString());
  }
  if (folders.isEmpty()) {
    folders << QCoreApplication::translate("DraftFonts", "None");
  }
  report.details.window = QCoreApplication::translate("DraftFonts", "Font Substitutions");
  report.details.log = QStringLiteral("Font substitutions");
  report.details.title = report.message;
  if (!drawnWith.isEmpty()) {
    report.details.sections.append({QCoreApplication::translate("DraftFonts", "Drawn with other fonts"), drawnWith});
  }
  if (!notDrawn.isEmpty()) {
    report.details.sections.append({QCoreApplication::translate("DraftFonts", "Not drawn"), notDrawn});
  }
  report.details.sections.append({QCoreApplication::translate("DraftFonts", "Font folders"), folders});
  return report;
}

} // namespace mitcad::drawings
