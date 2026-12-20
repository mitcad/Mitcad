// SPDX-License-Identifier: MIT
#pragma once

#include <QColor>
#include <QIcon>
#include <QJsonObject>
#include <QPalette>

class QTableWidgetItem;

namespace mitcad {

// The colours of the Auto swatch on a cell's background (mitcad#5603): its
// halves are the two inks the view chooses from (measurementAutoColor), the
// dark one for a light background and the light one for a dark background;
// its frame is the one of them that the view would take on `background`,
// so that it reads on the cell (at least 3:1, docs/ui-conventions.md
// Colors rule 5) on the light and the dark theme alike. On the light theme
// that is the dark ink, as before; on the dark theme the light one (a
// near-black frame vanished on the dark cells at about 1.05:1).
struct AnnotationAutoSwatchColours {
  QColor frame;
  QColor dark;
  QColor light;
};
AnnotationAutoSwatchColours annotationAutoSwatchColours(const QColor& background);

// A swatch of an annotation's colour (mitcad#5575): a small square of the
// colour (swatchIcon); for Auto (an invalid colour) the square split
// corner to corner between the two inks the view chooses from, the dark
// one in its upper left half and the light one in its lower right half,
// framed for `background` (annotationAutoSwatchColours). Never the
// annotation's kind.
QIcon annotationColourSwatch(const QColor& colour, const QColor& background);

// The Annotations window's Color cell of an `annotations` query entry: the
// colour's name ("#d03030") or Auto (mitcad#894: none of its own) with its
// swatch as the decoration, drawn for the cells' background (`palette`'s
// Base), and for Auto a tooltip that says what it does.
void setAnnotationColourCell(QTableWidgetItem& item, const QJsonObject& annotation, const QPalette& palette);

} // namespace mitcad
