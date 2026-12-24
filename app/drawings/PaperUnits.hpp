// SPDX-License-Identifier: MIT
#pragma once

// A drawing's paper lengths in the unit they are shown in (mitcad#4580,
// app/COMMANDS.md "Drawing settings: Paper Units"): Drawing settings' Text
// Height, Center Line Reach, Extension Line Gap, Section Letter Gap, View
// Label Height and Grid are kept in paper mm and shown and typed in the
// drawing's Paper Units, the shown sheet's Units when it has none, the
// design's when the sheet has none either. Plain Qt Core.

#include <optional>

#include <QList>
#include <QPair>
#include <QString>

namespace mitcad::drawings {

// The unit the paper lengths are shown in: the drawing's own choice
// (`paperUnits`), else the sheet's Units (`sheetUnits`), else the design's
// length unit; "mm" when all three are empty or not units of the length
// table (lengthUnitSize).
QString paperUnit(const QString& paperUnits, const QString& sheetUnits, const QString& designUnit);

// `millimetres` as the text a paper-length field shows in `unit`, without
// the unit. In mm as the fields always showed it (six significant digits:
// "3.5", "-2.54"); in another unit as many decimals as resolve 0.0001 mm
// (6 in inches, 5 in cm, 3 in mils), trailing zeros left out: 3.5 mm is
// "0.137795" in, 5 mm "0.19685" in.
QString paperLengthText(double millimetres, const QString& unit);

// A paper length as a choice or a message names it: paperLengthText with
// the unit after a no-break space ("5 mm", "0.19685 in").
QString paperLengthCaption(double millimetres, const QString& unit);

// What was typed in a paper-length field in `unit`, in mm: a plain number
// with a decimal point or comma read in the unit ("0.25" in inches is 6.35
// mm), or a number with a unit of the length table ("2 mm", "0.1 in").
// Rounded to 1e-9 mm, so that 0.25 in is exactly 6.35. None for anything
// else (an expression, another word).
std::optional<double> paperLengthMillimetres(const QString& text, const QString& unit);

// A typed length (mm) just outside `minimum`..`maximum` that `unit` shows
// as the limit itself (0.070866 in is 1.7999964 mm, shown as 1.8 mm's
// text): the limit, so that a limit typed as the refusal names it is taken.
// Any other length as it is.
double paperLengthWithin(double millimetres, double minimum, double maximum, const QString& unit);

// The mm text the model's `edit_drawing` is sent for a length
// (drawingDefaultsEdit's value): as few digits as give the same number.
QString paperMillimetreValue(double millimetres);

// The range of a drawing's grid step in paper mm, the model's
// (core/model/src/drawing/def.rs MIN_GRID_STEP and MAX_GRID_STEP).
inline constexpr double kPaperGridStepMin = 0.1;
inline constexpr double kPaperGridStepMax = 100.0;

// What the Grid field of Drawing settings takes (mitcad#4703): one of its
// `choices` ((step in paper mm, caption) pairs) by its caption, case and a
// no-break space aside; else a step typed in `unit` as a paper-length field
// takes it (paperLengthMillimetres, a limit as the refusal names it taken,
// paperLengthWithin). The step in paper mm, or none for a text that is no
// length or a step outside kPaperGridStepMin..kPaperGridStepMax.
std::optional<double> paperGridStep(const QString& text, const QList<QPair<QString, QString>>& choices,
                                    const QString& unit);

// The choices of Edit Title Block's Grid ((step in mm, caption) pairs,
// mitcad#6007): Off (0) by the caption `off`, 0.5 to 10 mm and, when it is
// none of these, the editor's own step `own` as the last one. The sizes are
// paperLengthCaption's in mm, a no-break space before the unit.
QList<QPair<QString, QString>> titleBlockGridChoices(double own, const QString& off);

} // namespace mitcad::drawings
