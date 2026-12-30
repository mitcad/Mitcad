// SPDX-License-Identifier: MIT
#pragma once

// Marking a document as its design file's (the model's mark_saved, P8)
// without letting a failure end the application (mitcad#4281). Its callers
// have written or read the file already: when the model refuses the mark
// (the memory guard of model commands refused mark_saved after Save until
// it became one of the commands the guard does not stop), the file is
// saved and only the window's saved state is not updated, which the
// caller says instead of the exception ending MitCad.

#include <exception>

#include <QCoreApplication>
#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "framework/Json.hpp"
#include "mcp/LogNames.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {

// Marks `document` as its design file's, just opened: unmodified, unless
// `followed` (update_links' answer; empty when no link was followed) says
// that names of the file went for those of its linked designs
// (`names_replaced`, mitcad#7823), which only a save puts into the file: it
// stays modified then. Never throws: a model error is logged with `what`
// (the file or the design it is) and returned as a person reads it
// (errorText); empty when the document was marked.
inline QString markOpenedState(Document& document, const QJsonObject& followed, const QString& what) {
  try {
    QJsonObject mark{{QStringLiteral("cmd"), QStringLiteral("mark_saved")}};
    if (!followed.value(QStringLiteral("names_replaced")).toArray().isEmpty()) {
      mark.insert(QStringLiteral("names_replaced"), true);
    }
    document.command(rustStr(compactJson(mark)));
    return {};
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("%1 was not marked saved: %2").arg(what, logname::text(modelText(error)));
    return errorText(error);
  }
}

// Marks `document` saved: the model reports it unmodified until its
// revision changes. Never throws, as markOpenedState.
inline QString markSavedState(Document& document, const QString& what) { return markOpenedState(document, {}, what); }

// Whether the `document` query's answer is of a design with changes
// somebody made: modified, and not by its opening alone, which took names
// from its linked designs (mitcad#7823) and does so again the next time.
inline bool editedByUser(const QJsonObject& document) {
  return document.value(QStringLiteral("modified")).toBool() &&
         !document.value(QStringLiteral("names_replaced")).toBool();
}

// What the status line says when `file` was written but its window could
// not mark the design saved (`error`, markSavedState's).
inline QString savedStateFailureText(const QString& file, const QString& error) {
  return QCoreApplication::translate("SavedState", "%1 is saved, but the window could not mark it as saved: %2")
      .arg(file, error);
}

} // namespace mitcad
