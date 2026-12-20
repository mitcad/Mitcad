// SPDX-License-Identifier: MIT
// The choices of the drawing panel's drafting sections (mitcad#4743,
// mitcad#5543): Color, Line Type and Line Weight as the Layers section,
// the Properties section and the Model tab's defaults show them, and a
// number typed in a field. Defined in DrawingWorkspaceLayers.cpp.
#pragma once

#include <optional>

#include <QJsonArray>
#include <QJsonValue>
#include <QString>

class QComboBox;
class QWidget;

namespace mitcad::drawings {

// A number typed in a field, '.' or ',' its decimal sign.
std::optional<double> typedNumber(const QString& text);
// Shows a color (256 by layer, 0 by block, an index or "#rrggbb"; null
// none) in a Color choice, adding it when the choice does not name it.
void showColor(QComboBox* combo, const QJsonValue& color, const QString& rgb);
// The Color choice: ByLayer and ByBlock with `byLayer`, the index colors
// in words beside their swatches, then Index Color… and True Color….
QComboBox* colorChoice(const QJsonValue& color, const QString& rgb, bool byLayer);
// The color a Color choice's item `key` gives, asking in a dialog for
// Index Color… and True Color… (from `before`); undefined when cancelled.
QJsonValue chosenColor(const QString& key, QWidget* parent, const QJsonValue& before);
// The Line Type choice: ByLayer and ByBlock with `byLayer`, then the
// drawing's loaded line types (`drafting_layers`' `linetypes`).
QComboBox* linetypeChoice(const QJsonArray& linetypes, const QString& current, bool byLayer);
// The Line Weight choice: ByLayer and ByBlock with `byLayer`, then
// Default and the standard weights; each item's data the weight's number.
QComboBox* lineweightChoice(const QJsonArray& weights, const QJsonValue& current, bool byLayer);

} // namespace mitcad::drawings
