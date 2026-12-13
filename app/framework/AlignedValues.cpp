// SPDX-License-Identifier: MIT
#include "AlignedValues.hpp"

#include <algorithm>

#include <QChar>
#include <QFontMetricsF>
#include <QPainter>
#include <QRectF>

#include "../browser/DecimalAlign.hpp"
#include "LengthUnits.hpp"

namespace mitcad {
namespace {

// Signs that read as part of their number, not as a unit of their own.
bool staysWithNumber(const QString& unit) {
  return unit == QString(QChar(0x00B0)) || unit == QStringLiteral("%");
}

} // namespace

std::optional<AlignedParts> splitAlignedValue(const QString& text) {
  // Measure's other unit after the design's: "25.4 mm (1.000 in)".
  const QString main = withoutOtherUnit(text);
  const std::optional<NumberParts> parts = splitNumber(main);
  if (!parts) {
    return std::nullopt;
  }
  AlignedParts aligned;
  aligned.integer = parts->integer;
  aligned.fraction = parts->fraction;
  aligned.unit = parts->unit;
  if (main.size() < text.size()) {
    aligned.suffix = text.mid(main.size());
  }
  if (staysWithNumber(parts->unit)) {
    // "180°", "45.5 %": against the number as written.
    aligned.fraction = main.trimmed().mid(parts->integer.size());
    aligned.unit.clear();
  }
  return aligned;
}

QFont tabularDigits(QFont font) {
  font.setFeature("tnum", 1);
  return font;
}

AlignedWidths measureAlignedValue(const QString& text, const QFont& font) {
  AlignedWidths widths;
  const std::optional<AlignedParts> parts = splitAlignedValue(text);
  if (!parts) {
    widths.whole = QFontMetricsF(font).horizontalAdvance(text);
    return widths;
  }
  const QFontMetricsF metrics(tabularDigits(font));
  widths.number = true;
  widths.integer = metrics.horizontalAdvance(parts->integer);
  widths.fraction = metrics.horizontalAdvance(parts->fraction);
  widths.unit = metrics.horizontalAdvance(parts->unit);
  widths.suffix = metrics.horizontalAdvance(parts->suffix);
  widths.whole = widths.integer + widths.fraction + widths.unit + widths.suffix;
  return widths;
}

AlignedBlock layoutAlignedBlock(const std::vector<AlignedWidths>& values, double gap) {
  double integer = 0.0;
  double fraction = 0.0;
  bool unit = false;
  for (const AlignedWidths& value : values) {
    if (value.number) {
      integer = std::max(integer, value.integer);
      fraction = std::max(fraction, value.fraction);
      unit = unit || value.unit > 0.0;
    }
  }
  AlignedBlock block;
  block.axis = integer;
  block.unitStart = integer + fraction + (unit ? gap : 0.0);
  for (const AlignedWidths& value : values) {
    block.width = std::max(block.width, placeAlignedValue(block, value).end);
  }
  return block;
}

AlignedPlace placeAlignedValue(const AlignedBlock& block, const AlignedWidths& value) {
  AlignedPlace place;
  if (!value.number) {
    place.end = value.whole;
    return place;
  }
  place.number = true;
  place.integerX = block.axis - value.integer;
  place.axisX = block.axis;
  double end = block.axis + value.fraction;
  if (value.unit > 0.0) {
    place.unitX = block.unitStart;
    end = block.unitStart + value.unit;
  }
  if (value.suffix > 0.0) {
    place.suffixX = end;
    end += value.suffix;
  }
  place.end = end;
  return place;
}

void drawAlignedValue(QPainter* painter, const QRectF& rect, const QString& text, const QFont& font,
                      const AlignedBlock& block) {
  const int flags = static_cast<int>(Qt::AlignLeft) | static_cast<int>(Qt::AlignVCenter) |
                    static_cast<int>(Qt::TextSingleLine) | static_cast<int>(Qt::TextDontClip);
  painter->save();
  const std::optional<AlignedParts> parts = splitAlignedValue(text);
  if (!parts) {
    painter->setFont(font);
    painter->drawText(rect, flags, text);
    painter->restore();
    return;
  }
  painter->setFont(tabularDigits(font));
  const AlignedWidths widths = measureAlignedValue(text, font);
  const AlignedPlace place = placeAlignedValue(block, widths);
  const auto draw = [&](double x, double width, const QString& part) {
    if (!part.isEmpty()) {
      painter->drawText(QRectF(rect.left() + x, rect.top(), width, rect.height()), flags, part);
    }
  };
  draw(place.integerX, widths.integer, parts->integer);
  draw(place.axisX, widths.fraction, parts->fraction);
  if (place.unitX >= 0.0) {
    draw(place.unitX, widths.unit, parts->unit);
  }
  if (place.suffixX >= 0.0) {
    draw(place.suffixX, widths.suffix, parts->suffix);
  }
  painter->restore();
}

} // namespace mitcad
