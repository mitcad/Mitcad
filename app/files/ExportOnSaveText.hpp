// SPDX-License-Identifier: MIT
#pragma once

// The names of Export on Save's formats and the Browser row's text
// (mitcad#7241, app/command-notes/export-on-save.md). Header only: the
// Browser's sources need nothing else of it.

#include <QCoreApplication>
#include <QString>
#include <QStringList>

namespace mitcad::export_on_save {

// The formats a save writes, as the model names them, in the model's order
// (EXPORT_ON_SAVE_FORMATS).
inline QStringList formats() {
  return {QStringLiteral("step"), QStringLiteral("stl"), QStringLiteral("3mf")};
}

// "STEP", "STL", "3MF": the format as it is written, the same in every
// language.
inline QString formatName(const QString& format) { return format.toUpper(); }

// What the row says of the formats written: "Off" for none, else their
// names.
inline QString formatsText(const QStringList& written) {
  if (written.isEmpty()) {
    return QCoreApplication::translate("ExportOnSave", "Off");
  }
  QStringList names;
  for (const QString& format : written) {
    names << formatName(format);
  }
  return names.join(QStringLiteral(", "));
}

// The Browser's row: "Export on Save: STEP, STL".
inline QString rowText(const QStringList& written) {
  return QCoreApplication::translate("ExportOnSave", "Export on Save: %1").arg(formatsText(written));
}

} // namespace mitcad::export_on_save
