// SPDX-License-Identifier: MIT
#include "AnnotationColourCell.hpp"

#include <QCoreApplication>
#include <QPainter>
#include <QPixmap>
#include <QPointF>
#include <QPolygonF>
#include <QTableWidgetItem>

#include "../framework/Icons.hpp"
#include "MeasurementDrawing.hpp"

namespace mitcad {

AnnotationAutoSwatchColours annotationAutoSwatchColours(const QColor& background) {
  AnnotationAutoSwatchColours colours;
  colours.dark = measurementAutoColor(QColor(Qt::white));
  colours.light = measurementAutoColor(QColor(Qt::black));
  // The ink Auto takes on this background: the one that reads on it.
  colours.frame = measurementAutoColor(background);
  return colours;
}

QIcon annotationColourSwatch(const QColor& colour, const QColor& background) {
  if (colour.isValid()) {
    return swatchIcon(colour);
  }
  // The same square as swatchIcon's, its upper left half in the ink for a
  // light background, its lower right half in the one for a dark one, and
  // its frame in the ink that reads on the cell (mitcad#5603).
  const AnnotationAutoSwatchColours colours = annotationAutoSwatchColours(background);
  QPixmap pixmap(12, 12);
  pixmap.fill(Qt::transparent);
  QPainter painter(&pixmap);
  painter.setPen(Qt::NoPen);
  painter.setBrush(colours.dark);
  painter.drawPolygon(QPolygonF{QPointF(0.0, 0.0), QPointF(12.0, 0.0), QPointF(0.0, 12.0)});
  painter.setBrush(colours.light);
  painter.drawPolygon(QPolygonF{QPointF(12.0, 0.0), QPointF(12.0, 12.0), QPointF(0.0, 12.0)});
  painter.setPen(colours.frame);
  painter.setBrush(Qt::NoBrush);
  painter.drawRect(0, 0, 11, 11);
  painter.end();
  return QIcon(pixmap);
}

void setAnnotationColourCell(QTableWidgetItem& item, const QJsonObject& annotation, const QPalette& palette) {
  const QColor colour(annotation.value(QStringLiteral("color")).toString());
  item.setText(colour.isValid() ? colour.name() : QCoreApplication::translate("mitcad::AnnotationsWindow", "Auto"));
  item.setIcon(annotationColourSwatch(colour, palette.color(QPalette::Base)));
  item.setToolTip(colour.isValid() ? QString()
                                   : QCoreApplication::translate(
                                         "mitcad::AnnotationsWindow",
                                         "Automatic: dark on a light background, light on a dark one"));
}

} // namespace mitcad
