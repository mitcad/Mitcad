// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QChar>
#include <QLocale>
#include <QString>

namespace mitcad {

// Lengths in the design's unit (mitcad#1165, app/COMMANDS.md "Length
// defaults in the design's unit"): a command's length default converted to
// a sensible value of the unit, and the lengths, areas and volumes the
// Browser and Measure show. Plain Qt Core, without the model: the callers
// pass the design's length unit ("mm", "cm", "m", "in", "ft", ...).

// The size of a length unit in mm: mm, cm, m, um, in, ft, mil, yd; 1 for
// any other text.
double lengthUnitSize(const QString& unit);

// A number with at most `decimals` decimals, without trailing zeros, "-0"
// as "0".
QString plainDecimal(double value, int decimals);

// `millimetres` as a sensible value of `unit`, in that unit. The metric
// units take the exact value (10 mm is 1 cm); in, ft, yd and mil the
// nearest value of a small table of the unit's usual sizes (in: 0.05,
// 0.1, 0.125, 0.25, 0.5, 0.75, 1, 1.5, 2, ..., 12, 16, 24, ..., 96; ft:
// 1, 2, 2.5 and 5 in each decade below a foot, 1, 1.5, 2, 2.5, 3, 4, 5, 6
// and 8 from a foot up), nearest by ratio (10 mm is 0.5 in, 2 mm 0.1 in, 1
// mm 0.05 in, 400 mm 16 in). Beyond the table, two significant digits.
// The sign is kept.
double niceLength(double millimetres, const QString& unit);

// A command's length default in the design's unit (InputDef::defaultText,
// applied where a panel's field gets it): a number in mm ("10 mm") or a
// bare number, which commands write in mm too ("2"), becomes the nice
// value of the unit with the unit ("0.5 in"). Unchanged: a design in mm
// (or a unit not in the table), an empty text, an expression ("d1 * 2"),
// a number in another unit ("1 in"), a bare 0.
QString defaultLengthText(const QString& text, const QString& unit);

// Lengths kept at their size in another unit (mitcad#3032).

// `millimetres` as a value of `unit` with the unit, the same length: as
// few decimals as keep it within 1e-8 mm (at most 12), so 2 mm is
// "0.0787401575 in", 50.8 mm "2 in", 0.1181102362 in back in mm "3 mm".
// A unit not in the table is taken as mm.
QString exactLengthText(double millimetres, const QString& unit);

// A command's length default in the design's unit at the same length (a
// plain Hole's Diameter and recess sizes, InputDef::sameLengthDefault): a
// number in mm or a bare number ("6 mm", "6") becomes exactLengthText's
// text ("0.2362204724 in"). Unchanged as in defaultLengthText.
QString sameLengthText(const QString& text, const QString& unit);

// A plain length, a number with a unit of the table ("2 mm", "0.1 in") or a
// bare number read in `bareUnit` ("2"), in mm; `written` gets the unit
// written in it (empty for a bare number). None for an expression, another
// unit, or a bare number without a `bareUnit` of the table.
std::optional<double> plainLength(const QString& text, const QString& bareUnit, QString* written = nullptr);

// A length, an area and a volume in mm, mm² and mm³ as Measure and the
// Browser show them in the design's unit: "12.7 mm", "0.5 in", "2 in²",
// "1 in³". The decimals follow the unit's size: 3 for mm, 4 for cm and in,
// more for larger units (a mm design shows what it showed before).
QString lengthInUnit(double millimetres, const QString& unit);
QString areaInUnit(double squareMillimetres, const QString& unit);
QString volumeInUnit(double cubicMillimetres, const QString& unit);
// How far something turned, for a message (mitcad#6065): "30.5°", one
// decimal, and two under 1° so that a turn of 0.01° or more never reads 0°.
QString turnInDegrees(double degrees);
// A coordinate in the design's unit without the unit ("0.5"), for points.
QString coordinateInUnit(double millimetres, const QString& unit);

// A field that edits a small length stored in mm in another unit
// (mitcad#2787, Preferences' Import tolerance in the unit of Default units
// for new designs): its range `minimum`..`maximum` in the unit, the
// `decimals` that resolve the smallest value as the millimetre field did (3
// for mm, 4 for cm, 6 for m) and one more for a unit that is no power of
// ten of the millimetre (6 for in: 0.01 mm is 0.000394 in, 7 for ft), so a
// small value stays told from zero, and a `step` of the resolution without
// that extra decimal (0.001 mm, 0.00001 in). The value is kept in mm: the
// field only shows it (lengthUnitSize converts).
struct UnitLengthField {
  double minimum = 0.0;
  double maximum = 0.0;
  int decimals = 3;
  double step = 0.001;
};
UnitLengthField unitLengthField(double minimumMillimetres, double maximumMillimetres, const QString& unit);

// The readouts of the analysis and inspect commands (legends, result
// areas, labels in the view) in the design's length unit (mitcad#3449,
// after Minimum Distance's in mitcad#3391). A design in mm, or an empty or
// unknown unit: `millimetreText`, the words a readout always showed ("0.80
// mm", "62.8 mm²"), so a mm design reads as before; another unit: the value
// in it (lengthInUnit, areaInUnit, coordinateInUnit: "0.0315 in",
// "0.09734 in²", "0.5"). Log lines keep their mm and do not use these.
bool millimetreUnit(const QString& unit);
QString readoutLength(double millimetres, const QString& unit, const QString& millimetreText);
QString readoutArea(double squareMillimetres, const QString& unit, const QString& millimetreText);
QString readoutCoordinate(double millimetres, const QString& unit, const QString& millimetreText);
// A curvature given in 1/mm (`power` 1) or 1/mm² (`power` 2) in the
// design's unit, the number without the unit: 0.1 1/mm is 2.54 1/in.
double curvatureInUnit(double perMillimetre, int power, const QString& unit);

// The CNC dialogs' lengths and feeds in the design's length unit, or a
// setup's Program Units (mitcad#6456, app/COMMANDS.md "CNC dialogs in the
// design's unit"). The values are kept in mm and mm/min.

// A length as a field shows it and reads it back: at most four decimals,
// "6 mm", "0.2362 in"; the number alone. cmd::lengthText's text.
QString fieldNumberInUnit(double millimetres, const QString& unit);
QString fieldLengthInUnit(double millimetres, const QString& unit);

// A text to read keeps a number and its unit on one line with a nonbreaking
// space (mitcad#6662, docs/ui/words.md "Values and keys"). A field that is
// typed into has the ordinary space the user types too (fieldLengthInUnit),
// and so have the log lines (withPlainSpaces).
inline constexpr QChar kNoBreakSpace{0x00A0};
// fieldLengthInUnit's text, to read: in a sentence, a table's cell, a
// tooltip, the placeholder of an empty field.
QString lengthToRead(double millimetres, const QString& unit);
// A translated text before its values are put in: the space after each
// placeholder of `places` ("13": after %1 and %3), where its unit follows,
// made nonbreaking. The unit is the language's own ("%1 rpm", "%1 U/min").
QString unitsJoined(QString text, const char* places);
// A number with its unit, to read: `text` ("400 mm³", lengthInUnit's and its
// kin's) with its spaces made nonbreaking.
inline QString keptOnOneLine(QString text) { return text.replace(QLatin1Char(' '), kNoBreakSpace); }
// `text` with ordinary spaces, for a log line or a search.
inline QString withPlainSpaces(QString text) { return text.replace(kNoBreakSpace, QLatin1Char(' ')); }

// The decimals in `unit` that show at least what `millimetreDecimals` show
// in mm: 1 is 1 in mm, 2 in cm, 3 in inches.
int decimalsInUnit(int millimetreDecimals, const QString& unit);
// A feed's unit, a length per minute ("mm/min", "in/min") and per turn of
// the spindle ("mm/rev", "in/rev").
QString feedUnit(const QString& unit);
QString feedPerTurnUnit(const QString& unit);
// A feed to read with at most four decimals, "800 mm/min", "31.4961 in/min".
// This and the three below have the nonbreaking space.
QString feedInUnit(double millimetresPerMinute, const QString& unit);
// A feed to read, not to edit: a whole number of mm/min with the locale's
// digit groups, in inches at most two decimals ("6,000 mm/min", "23.62
// in/min").
QString roundedFeedInUnit(double millimetresPerMinute, const QString& unit, const QLocale& locale = QLocale());
// A feed per turn with four significant digits, "0.25 mm/rev", "0.007874
// in/rev".
QString feedPerTurnInUnit(double millimetres, const QString& unit);
// A cutting speed: "120.0 m/min", with an inch, foot, yard or mil "394
// ft/min"; its unit alone, "m/min" or "ft/min".
QString surfaceSpeedUnit(const QString& unit);
QString surfaceSpeedInUnit(double metresPerMinute, const QString& unit, const QLocale& locale = QLocale());

// Fractional inches (mitcad#3252, the model's `length_display`, set in
// Manage › Design › Units…): how a design shows lengths, apart from its
// length unit, which typed bare numbers are read in.
enum class LengthDisplay {
  Decimal,          // decimals of the design's unit, the default
  FractionalInches, // 122 1/2"
  FeetInches,       // 10' 2 1/2"
};

// The display of the model's name ("decimal", "fractional_inches",
// "feet_inches"); Decimal for any other text. Inline: Command.cpp, which
// targets without LengthUnits.cpp compile (mitcad-cli's glTF export, the
// bundled view tests), reads the display with it.
inline LengthDisplay lengthDisplayFromName(const QString& name) {
  if (name == QLatin1String("fractional_inches")) {
    return LengthDisplay::FractionalInches;
  }
  if (name == QLatin1String("feet_inches")) {
    return LengthDisplay::FeetInches;
  }
  return LengthDisplay::Decimal;
}
inline QString lengthDisplayName(LengthDisplay display) {
  switch (display) {
  case LengthDisplay::FractionalInches:
    return QStringLiteral("fractional_inches");
  case LengthDisplay::FeetInches:
    return QStringLiteral("feet_inches");
  case LengthDisplay::Decimal:
    break;
  }
  return QStringLiteral("decimal");
}

// The resolution of the fractional display: 1/64 inch.
constexpr int kInchFractions = 64;

// `millimetres` as fractional inches, `122 1/2"`, or feet and fractional
// inches, `10' 2 1/2"`: rounded to the nearest 1/64 inch, the fraction in
// lowest terms (`3/4"`) and left out when there is none (`12"`), a space
// between the whole inches and the fraction. Feet only from a whole foot
// up (`2 1/2"`, `1' 0"`); a length that rounds up to a whole foot carries
// into the feet (11.999 in is `1' 0"`). A negative length has its sign in
// front (`-1 5/8"`, `-10' 2 1/2"`); zero, and a length that rounds to it,
// is `0"`. Each text typed into a value field reads back as the length
// shown. Empty for Decimal, or a length too large to count in 64ths.
QString fractionalLengthText(double millimetres, LengthDisplay display);

// A design's lengths as they are shown: its unit and its display.
struct LengthFormat {
  QString unit;
  LengthDisplay display = LengthDisplay::Decimal;
  // Each length, area and volume also in the other unit after the design's
  // (mitcad#4288, Measure's "Also show in inches|millimeters"): "25.4 mm
  // (1.000 in)". Only Measure turns it on; coordinates stay as they are.
  bool otherUnit = false;
};

// A length as Measure shows it with the design's display: the fractional
// text, else lengthInUnit's decimals of the unit. Areas, volumes and
// coordinates stay decimals of the unit. With `otherUnit`, lengths, areas
// and volumes are followed by the other unit's text in parentheses
// (withOtherUnit), and a decimal inch design's own lengths have at least 3
// decimals then, as the other unit's inches: "1.000 in (25.4 mm)",
// "0.0315 in (0.8 mm)".
QString lengthInUnit(double millimetres, const LengthFormat& format);
QString areaInUnit(double squareMillimetres, const LengthFormat& format);
QString volumeInUnit(double cubicMillimetres, const LengthFormat& format);
QString coordinateInUnit(double millimetres, const LengthFormat& format);

// A signed component of a distance as Measure shows it (mitcad#3551: its
// Δx, Δy and Δz in the panel and in the view): lengthInUnit's text, its
// sign kept, never "-0". A component of at least `kept` mm that this text
// would show as zero gets more decimals of the unit, as many as show it
// (at most 12), its sign kept; with fractional inches that is the decimals
// of an inch ("0.0004 in"). A smaller one is zero ("0 mm", "0\"").
QString componentLengthInUnit(double millimetres, const LengthFormat& format, double kept = 1e-6);

// Measure's second unit (mitcad#4288): a metric design (mm, cm, m, um, or
// an empty or unknown unit, which reads as mm) also shows inches, an
// imperial one (in, ft, yd, mil, also with fractional inches) millimetres.
// "in" or "mm".
QString otherLengthUnit(const QString& unit);
// A length, an area and a volume in the other unit of a design in `unit`:
// inches with 3 decimals ("1.000 in", "-0.500 in", never "-0.000 in"),
// square and cubic inches with the decimals an inch design shows ("1.55
// in²"); millimetres as a design in mm shows them ("25.4 mm", "645.16 mm²").
QString otherUnitLength(double millimetres, const QString& unit);
QString otherUnitArea(double squareMillimetres, const QString& unit);
QString otherUnitVolume(double cubicMillimetres, const QString& unit);
// The design's text followed by the other unit's: "25.4 mm (1.000 in)".
QString withOtherUnit(const QString& shown, const QString& other);
// The design's part of a text that withOtherUnit made ("25.4 mm",
// "Distance 25.4 mm"), what Copy puts on the clipboard; any other text as
// it is. Only a trailing " (<number> in|mm[²|³])" is taken off.
QString withoutOtherUnit(const QString& text);

} // namespace mitcad
