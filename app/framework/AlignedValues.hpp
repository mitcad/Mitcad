// SPDX-License-Identifier: MIT
#pragma once

// Values stacked in the rows of one card on a shared decimal axis
// (mitcad#4540, docs/ui-conventions.md "18. Alignment"): Measure's result
// card (framework/ResultRows) and the rows of one of its callouts in the
// view (view/MeasureReadoutOverlay). A value that is one number with an
// optional unit is split at its decimal separator (browser/DecimalAlign's
// splitNumber): its integer part, the sign included, ends at the axis (an
// integer's axis is its end), the separator and the fraction follow it,
// and the unit starts in a column of its own after the longest fraction,
// in tabular digits. A degree or percent sign stays against its number (in
// the fraction's place, not the unit column), and the other unit Measure
// shows in parentheses ("25.4 mm (1.000 in)", withoutOtherUnit) follows
// the unit. Any other text (a point "(x, y, z)", a word, "12 mm² (45 %)")
// starts at the block's left edge in its own font.
//
// Each value is measured in its own font, so that a main value in a larger
// type stands on the same axis as the rest.

#include <optional>
#include <vector>

#include <QFont>
#include <QString>

class QPainter;
class QRectF;

namespace mitcad {

// A value's parts as they are placed apart.
struct AlignedParts {
  QString integer;  // the sign and the digits before the separator: "-5"
  QString fraction; // the separator and its digits, a ° or % against them: ".843", "°", ".5 %"
  QString unit;     // the unit's column: "mm", "mm²"; empty for none
  QString suffix;   // after the unit: the other unit, " (1.000 in)"; empty for none
};

// The parts of a value that is one number with an optional unit (and the
// other unit after it); nothing for any other text.
std::optional<AlignedParts> splitAlignedValue(const QString& text);

// `font` with digits of one width (OpenType "tnum", where the font has them).
QFont tabularDigits(QFont font);

// The widths of a value's parts as drawn in a font.
struct AlignedWidths {
  bool number = false; // one number with an optional unit
  double integer = 0.0;
  double fraction = 0.0;
  double unit = 0.0;   // 0: no unit
  double suffix = 0.0; // 0: no other unit
  double whole = 0.0;  // a text that is no number: its width in the font
};

AlignedWidths measureAlignedValue(const QString& text, const QFont& font);

// The block of a column's values, from its left edge.
struct AlignedBlock {
  double axis = 0.0;      // the decimal separator: the widest integer part ends here
  double unitStart = 0.0; // the units start here: after the widest fraction and the gap
  double width = 0.0;     // up to the end of the widest value
};

// The block of these values; `gap` between the widest fraction and the
// units (none when no value has a unit). All zeros for none.
AlignedBlock layoutAlignedBlock(const std::vector<AlignedWidths>& values, double gap);

// Where a value's parts go in its block, from the block's left edge.
struct AlignedPlace {
  bool number = false;  // placed on the axis; else the text starts at 0
  double integerX = 0.0;
  double axisX = 0.0;   // where the fraction starts
  double unitX = -1.0;  // -1: no unit
  double suffixX = -1.0; // -1: no other unit
  double end = 0.0;     // the end of what it draws
};

AlignedPlace placeAlignedValue(const AlignedBlock& block, const AlignedWidths& value);

// Draws `text` in `rect` with the block's left edge at the rect's left,
// centred in its height: a number on the block's axis in tabular digits,
// other text from the left edge in `font`. The painter's pen is used.
void drawAlignedValue(QPainter* painter, const QRectF& rect, const QString& text, const QFont& font,
                      const AlignedBlock& block);

} // namespace mitcad
