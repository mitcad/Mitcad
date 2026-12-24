// SPDX-License-Identifier: MIT
#pragma once

#include <QColor>
#include <QIcon>
#include <QJsonObject>
#include <QRectF>
#include <QSize>

class QPainter;
class QWidget;

// A symbol of the Symbol Library as the lists, the Export as Symbol card and
// the contact sheets paint it (mitcad#6225): the answer of the model's
// `symbol_picture` or `symbol_selection` (`rect`, `draw`), its lines, fills
// and texts painted as the drawing area paints them.
namespace mitcad::symbols {

// The picture fitted into `area` with a margin, its middle in the area's.
// `ink` paints what has no color of its own, `paper` what is masked. With
// `base` the base point's cross is painted too.
void paintSymbolPicture(QPainter& painter, const QRectF& area, const QJsonObject& picture, const QColor& ink,
                        const QColor& paper, bool base = false);

// The picture as a list's icon, of `size` in `widget`'s colors and pixels.
QIcon symbolIcon(const QJsonObject& picture, const QSize& size, const QWidget* widget);

} // namespace mitcad::symbols
