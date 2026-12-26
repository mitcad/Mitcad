// SPDX-License-Identifier: MIT
#pragma once

// The sketch's open and closed outlines after Insert SVG or Insert DXF (the
// insert's answer `outlines`, mitcad#5835), logged for UI tests with
// whether Clean Up… is offered (mitcad#5917): the hint that offers it is not
// logged, as hints are many.

#include <QDebug>
#include <QFileInfo>
#include <QJsonObject>
#include <QString>
#include "../mcp/LogNames.hpp"

namespace mitcad {

// The open outlines the insert's answer counts.
inline int insertedOpenOutlines(const QJsonObject& result) {
  return result.value(QStringLiteral("outlines")).toObject().value(QStringLiteral("open")).toInt();
}

// "Inserted messy.svg outlines: 1 open, 2 closed, Clean Up offered".
inline void logInsertedOutlines(const QString& path, const QJsonObject& result) {
  const QJsonObject outlines = result.value(QStringLiteral("outlines")).toObject();
  const int open = insertedOpenOutlines(result);
  qInfo().noquote() << QStringLiteral("Inserted %1 outlines: %2 open, %3 closed, Clean Up %4")
                           .arg(logname::file(QFileInfo(path).fileName()))
                           .arg(open)
                           .arg(outlines.value(QStringLiteral("closed")).toInt())
                           .arg(open > 0 ? QStringLiteral("offered") : QStringLiteral("not offered"));
}

} // namespace mitcad
