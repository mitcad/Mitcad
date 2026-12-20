// SPDX-License-Identifier: MIT
// The backgrounds of 2D drafting (mitcad#5227, app/COMMANDS.md "2D drafting:
// the backgrounds"): Preferences › Display's Model space background, Sheet
// paper and Around the sheet given to the Model tab's drawing area and to
// the sheet, at once when they change. The tiles carry their colors'
// indices and the ink is applied when painting, so a change paints the
// areas again from what they hold and asks the model nothing.
#include "DrawingWorkspace.hpp"

#include <QDebug>

#include "DraftBackground.hpp"
#include "DraftingCanvas.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {

void DrawingWorkspace::setUpDraftBackgrounds() {
  applyDraftBackgrounds();
  connect(&DraftBackgroundsNotifier::instance(), &DraftBackgroundsNotifier::changed, this,
          [this] { applyDraftBackgrounds(); });
}

void DrawingWorkspace::applyDraftBackgrounds() {
  const DraftBackgrounds backgrounds = savedDraftBackgrounds();
  if (m_draftCanvas != nullptr) {
    m_draftCanvas->setBackground(backgrounds.model);
  }
  if (m_sheetView != nullptr) {
    m_sheetView->setDraftBackgrounds(draftPaperColor(backgrounds), backgrounds.workspace);
  }
  qDebug().noquote() << QStringLiteral("Drafting backgrounds: %1").arg(backgrounds.describe());
}

bool DrawingWorkspace::draftBackgroundDark(bool onSheet) const {
  if (onSheet) {
    return m_sheetView != nullptr && draftBackgroundIsDark(m_sheetView->paperColor());
  }
  return m_draftCanvas != nullptr && m_draftCanvas->darkBackground();
}

} // namespace mitcad::drawings
