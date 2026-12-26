// SPDX-License-Identifier: MIT
// The DRAFTING tab of the ribbon (mitcad#5348, app/COMMANDS.md "2D
// drafting: the Model tab's ribbon"; on a sheet beside DRAWING, mitcad#6208,
// "2D drafting: the Drafting tab on a sheet"): its buttons (Draw, Modify,
// Annotate, Layers, Blocks) start the drafting commands on the command line
// as they are typed, in the model space or on the sheet's paper; the Layers
// group's Current Layer menu lists the drawing's layers and makes the one
// chosen current.
#include "DrawingWorkspace.hpp"

#include <QDebug>
#include <QJsonObject>
#include <QLineEdit>

#include "DraftCommandLine.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {

void DrawingWorkspace::startDraftCommand(const QString& command, const QString& option) {
  if (!isOpen() || m_cutSheet || command.isEmpty()) {
    return;
  }
  // A command running ends first, as Esc ends it: typed over it, the name
  // would be taken as that command's input.
  if (!m_draftLine->runningCommand().isEmpty()) {
    m_draftLine->cancel();
  }
  // So does a tool of the sheet (the DRAWING tab's, mitcad#6208): it would
  // take the command's clicks.
  endSheetTool();
  if (option.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Drafting command from the toolbar: %1").arg(command);
  } else {
    qDebug().noquote() << QStringLiteral("Drafting command from the toolbar: %1 %2").arg(command, option);
  }
  m_draftLine->giveText(command);
  // The option of its first step (Sketch Mode's constraints, mitcad#5926),
  // as typed after the command.
  if (!option.isEmpty() && !m_draftLine->runningCommand().isEmpty()) {
    m_draftLine->giveText(option);
  }
  // Values typed next go to the command line, as after the command typed.
  m_draftLine->field()->setFocus(Qt::OtherFocusReason);
}

void DrawingWorkspace::endSheetTool() {
  if (m_tool != nullptr && !m_modelShown) {
    setTool(nullptr);
  }
}

bool DrawingWorkspace::tellModelLine(QPointF at) {
  const int view = m_sheetView != nullptr ? m_sheetView->viewAt(at) : 0;
  if (view == 0 || edgeAt(view, at).isEmpty()) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Drafting pick on a line of the model in view %1").arg(view);
  // A click that picks nothing it can change is no error (mitcad#1174).
  setStatus(tr("This line comes from the 3D model: the drafting commands change only what is drawn on the paper."),
            false);
  return true;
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

void DrawingWorkspace::setDraftSketchMode(bool on) {
  // Only on the Model tab (mitcad#5926).
  const bool wanted = on && modelSpaceShown() && !m_cutSheet;
  if (wanted == m_draftSketchMode) {
    return;
  }
  // A command running ends, as Esc ends it, so that the tools of the tab
  // shown next start from no command.
  if (isOpen() && !m_draftLine->runningCommand().isEmpty()) {
    m_draftLine->cancel();
  }
  m_draftSketchMode = wanted;
  qDebug().noquote() << QStringLiteral("Drafting Sketch Mode: %1")
                            .arg(wanted ? QStringLiteral("on") : QStringLiteral("off"));
}

} // namespace mitcad::drawings
