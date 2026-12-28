// SPDX-License-Identifier: MIT
#pragma once

// Stepping a value field's number with Up and Down and the mouse wheel
// (mitcad#1254, app/COMMANDS.md "Stepping a value"): the command panel's
// value fields and the sketch's value fields (framework/ParameterField.hpp
// sends the keys, the wheel and its step buttons here, mitcad#2327), and
// the 3D view's value boxes (CommandSession::stepBoxValue). Text rules
// without widgets, so that they are unit tested (app/tests/value_step.cpp).
//
// A step is 1 in the unit the field shows (1 mm, 1 in, 1°, or 1 for a
// plain number), Shift 10 of it, the fine modifier 0.1 of it. Only a plain
// value is stepped: a number with an optional sign and at most one unit of
// the field's kind ("4", "10 mm", "0.5 in", "360 deg", "45°", "12,5 mm"),
// also after `name = ` (the field names its own parameter, mitcad#231). An
// expression or a parameter name ("d1*2", "d1", "10 mm + 2") is left as it
// is.

#include <limits>
#include <optional>

#include <QString>
#include <QtCore/qnamespace.h>

#include "ParameterSuggest.hpp"

namespace mitcad {

// The smallest value a step goes to, in mm (a length), degrees (an angle)
// or as the number itself (a count): a pattern's quantity is at least 1, a
// radius above 0. None by default. A step down stops at an inclusive
// minimum (a count of 3 stepped down by 10 is 1) and does not take a value
// to or below an exclusive one (a radius of 0.5 mm stays 0.5 mm on Down;
// Ctrl+Down makes it 0.4 mm). A step up is always taken, also from below
// the minimum.
struct ValueStepLimit {
  double minimum = -std::numeric_limits<double>::infinity();
  // The minimum itself is not a value: above it (a positive length).
  bool above = false;
  // The value's own steps, in mm or degrees (mitcad#7161: a pipe fitting's
  // angle by 45°, finely by 5°, a flange's by its bolt holes): a step goes
  // to the next multiple of `step`, with the fine modifier of `fine` (0:
  // `step`), and Shift is a plain step. 0: the steps of 1, 10 and 0.1.
  double step = 0.0;
  double fine = 0.0;
};

// The step for the modifiers held with Up, Down or the wheel: 1 without
// modifiers, 10 with Shift, 0.1 with the fine modifier; 0 for any other
// combination (not a step: the key is the field's or a shortcut's as
// before). The fine modifier is Ctrl on Windows and Linux. On macOS (where
// Qt reports the Command key as Ctrl) it is Option (Alt): Cmd+Up and
// Cmd+Down move the caret to the start and end of a text field, and the
// Control key with Up and Down is the system's Mission Control and
// application windows. The keypad flag of an arrow key on the keypad is
// ignored.
double valueStepFactor(Qt::KeyboardModifiers modifiers, bool macKeys);

// The line a stepping field's tooltip gets: "Up/Down steps the value;
// Shift ×10, Ctrl ×0.1" ("Option ×0.1" on macOS); of an angle with steps of
// its own "Up/Down steps by 45°; Ctrl by 5°".
QString valueStepHint(bool macKeys, const ValueStepLimit& limit = {});

// `text` stepped by `step` (signed, in the unit the text shows), kept in
// that unit with the decimals the text or the step has ("10 mm" + 10 is
// "20 mm", "0.5 in" + 1 is "1.5 in", "360 deg" + 0.1 is "360.1 deg", "4"
// + 1 is "5"; a decimal comma comes back as a point). The limit is applied
// in the shown unit: `bareUnit` is the size in mm of the unit a bare
// number of a length is read in (the design's length unit; a bare angle is
// in degrees). The text itself when the limit stops the step; nothing when
// the text is not a plain value of the kind (an expression, a parameter's
// name, a unit of another kind, a text field).
std::optional<QString> steppedValue(const QString& text, ParameterKind kind, double step,
                                    const ValueStepLimit& limit = {}, double bareUnit = 1.0);

// Where a plain value of the kind stands in `text`, by the rules
// steppedValue takes it by: its number with its sign and unit (or a ratio's
// percent sign), without a leading `name = ` and the blanks around it.
// Nothing when the text is not a plain value. What the fx list's choice
// replaces (ParameterField::activateFx, mitcad#7365).
struct PlainValueRange {
  int start = 0;
  int length = 0;
};
std::optional<PlainValueRange> plainValueRange(const QString& text, ParameterKind kind);

// The limit of a sketch dimension's value editor, by the dimension's type
// as the sketch query gives it and the range the sketch solver checks
// (core/sketch/src/lib.rs, DimensionKind::range): a signed horizontal or
// vertical distance and an angle have none; the distances between points,
// lines and curves (horizontal_distance, vertical_distance,
// point_line_distance, line_distance, tangent_distance,
// concentric_distance, tangent_circle_distance, tangent_point_distance)
// stop at 0; every other one (a distance between two
// points, a length, a radius, a diameter, an arc length) stays above 0.
ValueStepLimit sketchDimensionStepLimit(const QString& type, bool signedOffset);

// Step buttons (mitcad#2327): the up and down arrow pair at the right end
// of a field that steps (ParameterField). Whether `text` is a value they
// step: a plain value of the kind, as steppedValue takes it (an
// expression, a parameter's name, an empty field: the buttons show
// disabled).
bool valueSteppable(const QString& text, ParameterKind kind);

// The step buttons' tooltip: "Steps the value; Shift ×10, Ctrl ×0.1;
// hold to repeat" ("Option ×0.1" on macOS); of an angle with steps of its
// own "Steps by 45°; Ctrl by 5°; hold to repeat".
QString valueStepButtonHint(bool macKeys, const ValueStepLimit& limit = {});

} // namespace mitcad
