// SPDX-License-Identifier: MIT
#pragma once

// What every file written without a wing that is only its structure's
// reference says of it (mitcad#7196, docs/wings.md): one sentence, the same
// in each export's report. Plain Qt Core, header-only (the application,
// mitcad-cli's glTF writer and the unit tests).

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QString>
#include <QStringList>

namespace mitcad {

// A sentence for each such wing among `rows`: an answer's `left_out`, or the
// rows of the `instances` or `bodies` query (`body` or `uid`, `name`,
// `reference`, and `reference_of`, the structure's name, when the structure
// is in this design). A wing is told once, and not when it is among the
// bodies `written`; other rows say nothing.
inline QStringList leftOutWings(const QJsonArray& rows, const QStringList& written = {}) {
  QStringList seen = written;
  QStringList sentences;
  for (const QJsonValue& value : rows) {
    const QJsonObject row = value.toObject();
    const QString body = row.value(QStringLiteral("body")).toString(row.value(QStringLiteral("uid")).toString());
    if (!row.value(QStringLiteral("reference")).toBool() || seen.contains(body)) {
      continue;
    }
    seen << body;
    const QString name = row.value(QStringLiteral("name")).toString();
    const QString structure = row.value(QStringLiteral("reference_of")).toString();
    sentences << (structure.isEmpty()
                      ? QObject::tr("Left out: \"%1\", the reference of its wing structure.").arg(name)
                      //: %1 a wing, %2 the Wing Structure made in it.
                      : QObject::tr("Left out: \"%1\", the reference of \"%2\".").arg(name, structure));
  }
  return sentences;
}

} // namespace mitcad
