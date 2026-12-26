// SPDX-License-Identifier: MIT
// 2D drafting on the sheet (mitcad#4737, app/COMMANDS.md "2D drafting: the
// Model tab and the drafting view"): the drafting overlay painted into the
// sheet's picture over its items, the picture's backgrounds, and the
// drafting command line's Zoom and Pan on the sheet.
#include "DrawingSheetView.hpp"

#include <algorithm>
#include <utility>

#include <QDebug>
#include <QEvent>
#include <QPainter>
#include <QTransform>

namespace mitcad::drawings {

void DrawingSheetView::setDraftingOverlay(std::function<void(QPainter&, const QTransform&, double)> paint) {
  m_draftingOverlay = std::move(paint);
  draftingChanged();
}

void DrawingSheetView::setDraftBackgrounds(const QColor& paper, const std::optional<QColor>& surroundings) {
  const QColor opaque(paper.rgb());
  const bool same = opaque.rgb() == m_paper.rgb() && surroundings.has_value() == m_surroundings.has_value() &&
                    (!surroundings || surroundings->rgb() == m_surroundings->rgb());
  if (same) {
    return;
  }
  m_paper = opaque;
  m_surroundings = surroundings;
  // The picture painted again: the paper, round it and the ink.
  m_sheetPainted = false;
  m_paintWhy = QStringLiteral("background");
  update();
  qDebug().noquote() << QStringLiteral("Drawing sheet backgrounds: paper %1, round it %2")
                            .arg(m_paper.name(),
                                 m_surroundings ? QColor(m_surroundings->rgb()).name() : QStringLiteral("theme"));
}

QColor DrawingSheetView::surroundingsColor() const {
  return m_surroundings ? QColor(m_surroundings->rgb()) : backgroundColor(palette());
}

void DrawingSheetView::changeEvent(QEvent* event) {
  QWidget::changeEvent(event);
  // The theme changed (mitcad#6869): the kept picture has the color round
  // the paper in it, which follows the theme unless one is chosen.
  if (event->type() == QEvent::PaletteChange && m_sheetPainted && !m_surroundings) {
    m_sheetPainted = false;
    m_paintWhy = QStringLiteral("theme");
    update();
  }
}

void DrawingSheetView::draftingChanged() {
  // Only the picture: the sheet, its items and their places are as they
  // were.
  m_sheetPainted = false;
  m_paintWhy = QStringLiteral("drafting");
  update();
}

void DrawingSheetView::sheetUnchanged() {
  clearUpdating();
  if (m_editClock.isValid()) {
    m_editSheetCame = true;
  }
  qDebug().noquote() << QStringLiteral("Drawing sheet unchanged");
}

void DrawingSheetView::showSheetWindow(const QRectF& window) {
  const QRectF w = window.normalized();
  if (w.width() <= 0.0 || w.height() <= 0.0 || width() <= 0 || height() <= 0) {
    return;
  }
  m_zoom = std::clamp(std::min(width() / w.width(), height() / w.height()), 0.05, 200.0);
  const QPointF middle = w.center();
  m_origin = QPointF(width() / 2.0 - middle.x() * m_zoom, height() / 2.0 + middle.y() * m_zoom);
  m_fitted = false;
  logPlaces();
  sheetMoved();
}

void DrawingSheetView::zoomAboutMiddle(double factor) {
  if (!(factor > 0.0)) {
    return;
  }
  const QPointF middle(width() / 2.0, height() / 2.0);
  const QPointF under = toSheet(middle);
  m_zoom = std::clamp(m_zoom * factor, 0.05, 200.0);
  m_origin = QPointF(middle.x() - under.x() * m_zoom, middle.y() + under.y() * m_zoom);
  m_fitted = false;
  logPlaces();
  sheetMoved();
}

void DrawingSheetView::panSheetBy(const QPointF& by) {
  m_origin += QPointF(by.x() * m_zoom, -by.y() * m_zoom);
  m_fitted = false;
  logPlaces();
  sheetMoved();
}

QRectF DrawingSheetView::shownSheetWindow() const {
  const QPointF a = toSheet(QPointF(0.0, height()));
  const QPointF b = toSheet(QPointF(width(), 0.0));
  return QRectF(a, b).normalized();
}

} // namespace mitcad::drawings
