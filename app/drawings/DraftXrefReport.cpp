// SPDX-License-Identifier: MIT
// External references loaded when a DXF file opens (mitcad#5192; see
// DraftXrefReport.hpp). Plain Qt Core, read by the unit test
// draft_xref_report.
#include "DraftXrefReport.hpp"

#include <QCoreApplication>
#include <QStringList>

namespace mitcad::drawings {

QString draftXrefOpenMessage(const QJsonObject& answer) {
  const QJsonObject xrefs = answer.value(QStringLiteral("xrefs")).toObject();
  const int missing = xrefs.value(QStringLiteral("missing")).toInt();
  const int loops = xrefs.value(QStringLiteral("loops")).toInt();
  QStringList parts;
  if (missing > 0) {
    parts << QCoreApplication::translate("DraftXrefs", "%n external reference(s) of the drawing not found.", nullptr,
                                         missing);
  }
  if (loops > 0) {
    parts << QCoreApplication::translate("DraftXrefs",
                                         "%n external reference(s) of the drawing not loaded: each refers back to "
                                         "a drawing that holds it.",
                                         nullptr, loops);
  }
  return parts.join(QLatin1Char(' '));
}

QString draftXrefOpenLog(const QString& file, const QJsonObject& answer) {
  const QJsonObject xrefs = answer.value(QStringLiteral("xrefs")).toObject();
  return QStringLiteral("Opened %1: %2 external references loaded, %3 not found, %4 in a loop")
      .arg(file)
      .arg(xrefs.value(QStringLiteral("loaded")).toInt())
      .arg(xrefs.value(QStringLiteral("missing")).toInt())
      .arg(xrefs.value(QStringLiteral("loops")).toInt());
}

} // namespace mitcad::drawings
