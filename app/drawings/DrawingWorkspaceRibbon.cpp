// SPDX-License-Identifier: MIT
// The Model tab's ribbon (mitcad#5348, app/COMMANDS.md "2D drafting: the
// Model tab's ribbon"): while the Model tab shows the model space the
// window's ribbon shows its DRAFTING tab (Draw, Modify, Annotate, Layers,
// Blocks), whose buttons start the drafting commands on the command line as
// they are typed; the Layers group's Current Layer menu lists the drawing's
// layers and makes the one chosen current.
#include "DrawingWorkspace.hpp"

#include <QDebug>
#include <QJsonObject>
#include <QLineEdit>

#include "DraftCommandLine.hpp"

namespace mitcad::drawings {

void DrawingWorkspace::startDraftCommand(const QString& command) {
  if (!isOpen() || m_cutSheet || command.isEmpty()) {
    return;
  }
  // A command running ends first, as Esc ends it: typed over it, the name
  // would be taken as that command's input.
  if (!m_draftLine->runningCommand().isEmpty()) {
    m_draftLine->cancel();
  }
  qDebug().noquote() << QStringLiteral("Drafting command from the toolbar: %1").arg(command);
  m_draftLine->giveText(command);
  // Values typed next go to the command line, as after the command typed.
  m_draftLine->field()->setFocus(Qt::OtherFocusReason);
}

QJsonArray DrawingWorkspace::draftLayers() const {
  if (!isOpen()) {
    return {};
  }
  const QJsonObject answer =
      draftingQuery(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_layers")},
                                {QStringLiteral("drawing"), m_drawing}});
  return answer.value(QStringLiteral("layers")).toArray();
}

void DrawingWorkspace::makeDraftLayerCurrent(const QString& layer) {
  if (!isOpen() || layer.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Drafting current layer chosen on the toolbar: %1").arg(layer);
  runDraftCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_current_layer")},
                              {QStringLiteral("drawing"), m_drawing},
                              {QStringLiteral("layer"), layer}});
}

} // namespace mitcad::drawings
