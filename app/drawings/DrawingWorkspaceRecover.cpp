// SPDX-License-Identifier: MIT
// Recover typed on the drafting command line (mitcad#5229, app/COMMANDS.md
// "2D drafting: Recover of a damaged drawing file"): the command asks for
// the damaged .dxf or .dwg file and changes no drawing; its response's
// `recover` names the file, which the main window opens as a new design
// read with Recover (recoverRequested, files/MainWindowDraftRecover.cpp).
#include "DrawingWorkspace.hpp"
#include "../mcp/LogNames.hpp"

#include <QDebug>
#include <QFileInfo>
#include <QJsonValue>

namespace mitcad::drawings {

void DrawingWorkspace::takeDraftRecover(const QJsonObject& response) {
  const QJsonValue recover = response.value(QStringLiteral("recover"));
  if (!recover.isObject()) {
    return;
  }
  const QString path = recover.toObject().value(QStringLiteral("path")).toString();
  if (path.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Drafting Recover asked: %1").arg(logname::file(QFileInfo(path).fileName()));
  emit recoverRequested(path);
}

} // namespace mitcad::drawings
