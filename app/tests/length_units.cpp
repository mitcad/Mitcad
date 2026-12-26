// SPDX-License-Identifier: MIT
// Lengths in the design's unit (mitcad#1165): a command's length default
// converted to a sensible value of mm, cm, m, in and ft (the table of nice
// values), what stays as written, and the lengths, areas, volumes and
// points Measure and the Browser show.
#include "UnitTests.hpp"
#include "framework/LengthUnits.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <optional>

#include <QByteArray>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "length_units.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// A default's text in a unit, compared with what is expected (printed when
// it differs).
void expectDefault(const char* text, const char* unit, const char* expected, int line) {
  const QString got = mitcad::defaultLengthText(QString::fromUtf8(text), QString::fromUtf8(unit));
  if (got != QString::fromUtf8(expected)) {
    std::fprintf(stderr, "length_units.cpp:%d: \"%s\" in %s is \"%s\", not \"%s\"\n", line, text, unit,
                 got.toUtf8().constData(), expected);
    ++failures;
  }
}

#define EXPECT_DEFAULT(text, unit, expected) expectDefault(text, unit, expected, __LINE__)

bool near(double a, double b) { return std::abs(a - b) < 1e-9 * std::max(1.0, std::abs(b)); }

void sizeTests() {
  CHECK(near(mitcad::lengthUnitSize(QStringLiteral("mm")), 1.0));
  CHECK(near(mitcad::lengthUnitSize(QStringLiteral("cm")), 10.0));
  CHECK(near(mitcad::lengthUnitSize(QStringLiteral("m")), 1000.0));
  CHECK(near(mitcad::lengthUnitSize(QStringLiteral("in")), 25.4));
  CHECK(near(mitcad::lengthUnitSize(QStringLiteral("ft")), 304.8));
  CHECK(near(mitcad::lengthUnitSize(QStringLiteral("parsec")), 1.0));
}

// The nice values: metric exact, inches and feet from their tables,
// nearest by ratio.
void niceTests() {
  // Metric: exact.
  CHECK(near(mitcad::niceLength(10.0, QStringLiteral("mm")), 10.0));
  CHECK(near(mitcad::niceLength(10.0, QStringLiteral("cm")), 1.0));
  CHECK(near(mitcad::niceLength(1.75, QStringLiteral("cm")), 0.175));
  CHECK(near(mitcad::niceLength(2400.0, QStringLiteral("m")), 2.4));
  // Inches: the ticket's examples and a few more of the table.
  CHECK(near(mitcad::niceLength(10.0, QStringLiteral("in")), 0.5));
  CHECK(near(mitcad::niceLength(2.0, QStringLiteral("in")), 0.1));
  CHECK(near(mitcad::niceLength(1.0, QStringLiteral("in")), 0.05));
  CHECK(near(mitcad::niceLength(3.0, QStringLiteral("in")), 0.125));
  CHECK(near(mitcad::niceLength(6.0, QStringLiteral("in")), 0.25));
  CHECK(near(mitcad::niceLength(20.0, QStringLiteral("in")), 0.75));
  CHECK(near(mitcad::niceLength(25.4, QStringLiteral("in")), 1.0));
  CHECK(near(mitcad::niceLength(50.0, QStringLiteral("in")), 2.0));
  CHECK(near(mitcad::niceLength(100.0, QStringLiteral("in")), 4.0));
  CHECK(near(mitcad::niceLength(400.0, QStringLiteral("in")), 16.0));
  CHECK(near(mitcad::niceLength(600.0, QStringLiteral("in")), 24.0));
  CHECK(near(mitcad::niceLength(2400.0, QStringLiteral("in")), 96.0));
  CHECK(near(mitcad::niceLength(0.01, QStringLiteral("in")), 0.0005));
  CHECK(near(mitcad::niceLength(-5.0, QStringLiteral("in")), -0.2));
  // Beyond the table: two significant digits.
  CHECK(near(mitcad::niceLength(10000.0, QStringLiteral("in")), 390.0));
  // Feet: 1, 2, 2.5, 5 a decade below a foot, finer steps from a foot up.
  CHECK(near(mitcad::niceLength(10.0, QStringLiteral("ft")), 0.025));
  CHECK(near(mitcad::niceLength(1.0, QStringLiteral("ft")), 0.0025));
  CHECK(near(mitcad::niceLength(304.8, QStringLiteral("ft")), 1.0));
  CHECK(near(mitcad::niceLength(400.0, QStringLiteral("ft")), 1.5));
  CHECK(near(mitcad::niceLength(2400.0, QStringLiteral("ft")), 8.0));
  CHECK(near(mitcad::niceLength(0.0, QStringLiteral("ft")), 0.0));
}

// The default texts: converted where a panel's field gets them.
void defaultTests() {
  // A design in mm keeps every default as written.
  EXPECT_DEFAULT("10 mm", "mm", "10 mm");
  EXPECT_DEFAULT("2", "mm", "2");
  EXPECT_DEFAULT("0 mm", "mm", "0 mm");
  // cm and m: the exact value.
  EXPECT_DEFAULT("10 mm", "cm", "1 cm");
  EXPECT_DEFAULT("2", "cm", "0.2 cm");
  EXPECT_DEFAULT("1.75 mm", "cm", "0.175 cm");
  EXPECT_DEFAULT("2400 mm", "m", "2.4 m");
  EXPECT_DEFAULT("0.01 mm", "m", "0.00001 m");
  // in: the nice values (Extrude's 10 mm, a chamfer's bare 2, Sheet
  // Rules' 1 mm, BUILD's 400 mm spacing).
  EXPECT_DEFAULT("10 mm", "in", "0.5 in");
  EXPECT_DEFAULT("10mm", "in", "0.5 in");
  EXPECT_DEFAULT("2", "in", "0.1 in");
  EXPECT_DEFAULT("1 mm", "in", "0.05 in");
  EXPECT_DEFAULT("-5 mm", "in", "-0.2 in");
  EXPECT_DEFAULT("400 mm", "in", "16 in");
  EXPECT_DEFAULT("2400 mm", "in", "96 in");
  EXPECT_DEFAULT("0 mm", "in", "0 in");
  // ft.
  EXPECT_DEFAULT("2400 mm", "ft", "8 ft");
  EXPECT_DEFAULT("10 mm", "ft", "0.025 ft");
  // Left as written: a bare 0, an empty text, an expression, another unit,
  // an angle's text, a unit not in the table.
  EXPECT_DEFAULT("0", "in", "0");
  EXPECT_DEFAULT("", "in", "");
  EXPECT_DEFAULT("d1 * 2", "in", "d1 * 2");
  EXPECT_DEFAULT("1 in", "cm", "1 in");
  EXPECT_DEFAULT("2 cm", "in", "2 cm");
  EXPECT_DEFAULT("45 deg", "in", "45 deg");
  EXPECT_DEFAULT("10 mm", "parsec", "10 mm");
}

// What Measure and the Browser show: as before in mm, in the unit else.
void shownTests() {
  CHECK(mitcad::lengthInUnit(10.0, QStringLiteral("mm")) == QStringLiteral("10 mm"));
  CHECK(mitcad::lengthInUnit(12.34567, QStringLiteral("mm")) == QStringLiteral("12.346 mm"));
  CHECK(mitcad::lengthInUnit(-0.0001, QStringLiteral("mm")) == QStringLiteral("0 mm"));
  CHECK(mitcad::lengthInUnit(1.27, QStringLiteral("in")) == QStringLiteral("0.05 in"));
  CHECK(mitcad::lengthInUnit(25.4, QStringLiteral("in")) == QStringLiteral("1 in"));
  CHECK(mitcad::lengthInUnit(10.0, QStringLiteral("in")) == QStringLiteral("0.3937 in"));
  CHECK(mitcad::lengthInUnit(15.0, QStringLiteral("cm")) == QStringLiteral("1.5 cm"));
  CHECK(mitcad::lengthInUnit(304.8, QStringLiteral("ft")) == QStringLiteral("1 ft"));
  CHECK(mitcad::lengthInUnit(5.0, QString()) == QStringLiteral("5 mm"));
  // A turn in a message (mitcad#6065): never 0° from 0.01° on.
  CHECK(mitcad::turnInDegrees(0.01) == QString::fromUtf8("0.01°"));
  CHECK(mitcad::turnInDegrees(0.049) == QString::fromUtf8("0.05°"));
  CHECK(mitcad::turnInDegrees(0.5) == QString::fromUtf8("0.5°"));
  CHECK(mitcad::turnInDegrees(0.999) == QString::fromUtf8("1°"));
  CHECK(mitcad::turnInDegrees(30.0) == QString::fromUtf8("30°"));
  CHECK(mitcad::turnInDegrees(42.46) == QString::fromUtf8("42.5°"));
  CHECK(mitcad::areaInUnit(628.31853, QStringLiteral("mm")) == QString::fromUtf8("628.319 mm²"));
  CHECK(mitcad::areaInUnit(1290.32, QStringLiteral("in")) == QString::fromUtf8("2 in²"));
  CHECK(mitcad::areaInUnit(100.0, QStringLiteral("cm")) == QString::fromUtf8("1 cm²"));
  CHECK(mitcad::volumeInUnit(48000.0, QStringLiteral("mm")) == QString::fromUtf8("48000 mm³"));
  CHECK(mitcad::volumeInUnit(16387.064, QStringLiteral("in")) == QString::fromUtf8("1 in³"));
  CHECK(mitcad::coordinateInUnit(50.8, QStringLiteral("in")) == QStringLiteral("2"));
  CHECK(mitcad::coordinateInUnit(30.0, QStringLiteral("mm")) == QStringLiteral("30"));
  CHECK(mitcad::plainDecimal(-0.0, 3) == QStringLiteral("0"));
  CHECK(mitcad::plainDecimal(2.5, 3) == QStringLiteral("2.5"));
}

// Preferences' Import tolerance in the unit of new designs (mitcad#2787):
// 0.001 to 1 mm, as the millimetre field had it in mm; in inches 0.01 mm
// shows as 0.000394 in, the smallest value is not 0, and 0.001 in typed is
// 0.0254 mm.
void fieldTests() {
  const auto nearTolerance = [](double a, double b) { return std::abs(a - b) <= 1e-12 * std::max(1.0, std::abs(b)); };
  const mitcad::UnitLengthField mm = mitcad::unitLengthField(0.001, 1.0, QStringLiteral("mm"));
  CHECK(nearTolerance(mm.minimum, 0.001));
  CHECK(nearTolerance(mm.maximum, 1.0));
  CHECK(mm.decimals == 3);
  CHECK(nearTolerance(mm.step, 0.001));
  CHECK(mitcad::unitLengthField(0.001, 1.0, QString()).decimals == 3);
  CHECK(mitcad::unitLengthField(0.001, 1.0, QStringLiteral("cm")).decimals == 4);
  CHECK(mitcad::unitLengthField(0.001, 1.0, QStringLiteral("m")).decimals == 6);
  CHECK(mitcad::unitLengthField(0.001, 1.0, QStringLiteral("ft")).decimals == 7);
  const mitcad::UnitLengthField in = mitcad::unitLengthField(0.001, 1.0, QStringLiteral("in"));
  CHECK(in.decimals == 6);
  CHECK(nearTolerance(in.step, 0.00001));
  CHECK(nearTolerance(in.minimum, 0.001 / 25.4));
  CHECK(nearTolerance(in.maximum, 1.0 / 25.4));
  // What the field shows at its decimals.
  CHECK(QString::number(0.01 / 25.4, 'f', in.decimals) == QStringLiteral("0.000394"));
  CHECK(QString::number(in.minimum, 'f', in.decimals) != QStringLiteral("0.000000"));
  CHECK(nearTolerance(0.001 * mitcad::lengthUnitSize(QStringLiteral("in")), 0.0254));
  CHECK(0.001 >= in.minimum && 0.001 <= in.maximum);
}

// The same length in another unit (mitcad#3032): a plain Hole's defaults
// and a remembered value given in a design of another unit.
void sameLengthTests() {
  // The fewest decimals within 1e-8 mm.
  CHECK(mitcad::exactLengthText(2.0, QStringLiteral("in")) == QStringLiteral("0.0787401575 in"));
  CHECK(mitcad::exactLengthText(3.0, QStringLiteral("in")) == QStringLiteral("0.118110236 in"));
  CHECK(mitcad::exactLengthText(50.8, QStringLiteral("in")) == QStringLiteral("2 in"));
  CHECK(mitcad::exactLengthText(2.54, QStringLiteral("in")) == QStringLiteral("0.1 in"));
  CHECK(mitcad::exactLengthText(10.0, QStringLiteral("cm")) == QStringLiteral("1 cm"));
  CHECK(mitcad::exactLengthText(2.0, QStringLiteral("mm")) == QStringLiteral("2 mm"));
  CHECK(mitcad::exactLengthText(2.0, QStringLiteral("parsec")) == QStringLiteral("2 mm"));
  // Back from inches: the short text again (0.0787401575 in is
  // 2.0000000005 mm, 0.118110236 in 2.9999999944 mm).
  CHECK(mitcad::exactLengthText(0.0787401575 * 25.4, QStringLiteral("mm")) == QStringLiteral("2 mm"));
  CHECK(mitcad::exactLengthText(0.118110236 * 25.4, QStringLiteral("mm")) == QStringLiteral("3 mm"));
  // Within 1e-8 mm of the length.
  for (const double millimetres : {2.0, 3.0, 6.0, 10.0, 0.3, 1234.5678}) {
    const QString text = mitcad::exactLengthText(millimetres, QStringLiteral("in"));
    const std::optional<double> back = mitcad::plainLength(text, QString());
    CHECK(back && std::abs(*back - millimetres) <= 1e-8);
  }

  // A plain Hole's defaults: the same length, not the nice value.
  CHECK(mitcad::sameLengthText(QStringLiteral("6 mm"), QStringLiteral("in")) == QStringLiteral("0.2362204724 in"));
  CHECK(mitcad::sameLengthText(QStringLiteral("10 mm"), QStringLiteral("in")) == QStringLiteral("0.3937007874 in"));
  CHECK(mitcad::sameLengthText(QStringLiteral("3 mm"), QStringLiteral("in")) == QStringLiteral("0.118110236 in"));
  CHECK(mitcad::sameLengthText(QStringLiteral("6"), QStringLiteral("cm")) == QStringLiteral("0.6 cm"));
  CHECK(mitcad::sameLengthText(QStringLiteral("0 mm"), QStringLiteral("in")) == QStringLiteral("0 in"));
  // Left as written, as defaultLengthText leaves them.
  CHECK(mitcad::sameLengthText(QStringLiteral("6 mm"), QStringLiteral("mm")) == QStringLiteral("6 mm"));
  CHECK(mitcad::sameLengthText(QStringLiteral("0"), QStringLiteral("in")) == QStringLiteral("0"));
  CHECK(mitcad::sameLengthText(QStringLiteral("d1 * 2"), QStringLiteral("in")) == QStringLiteral("d1 * 2"));
  CHECK(mitcad::sameLengthText(QStringLiteral("2 cm"), QStringLiteral("in")) == QStringLiteral("2 cm"));
  CHECK(mitcad::sameLengthText(QStringLiteral("6 mm"), QStringLiteral("parsec")) == QStringLiteral("6 mm"));

  // Plain lengths: the unit written, a bare number in the unit given.
  QString written;
  std::optional<double> plain = mitcad::plainLength(QStringLiteral(" 0.1 in "), QStringLiteral("mm"), &written);
  CHECK(plain && near(*plain, 2.54) && written == QStringLiteral("in"));
  plain = mitcad::plainLength(QStringLiteral("2"), QStringLiteral("mm"), &written);
  CHECK(plain && near(*plain, 2.0) && written.isEmpty());
  plain = mitcad::plainLength(QStringLiteral("2"), QStringLiteral("in"));
  CHECK(plain && near(*plain, 50.8));
  CHECK(!mitcad::plainLength(QStringLiteral("2"), QString()));
  CHECK(!mitcad::plainLength(QStringLiteral("2 + 1"), QStringLiteral("mm")));
  CHECK(!mitcad::plainLength(QStringLiteral("width / 4"), QStringLiteral("mm")));
  CHECK(!mitcad::plainLength(QStringLiteral("2 parsec"), QStringLiteral("mm")));
}

// Fractional inches (mitcad#3252): a length as `122 1/2"` or
// `10' 2 1/2"`, to 1/64 inch, with its sign, zero and the carry over a
// whole foot.
void expectFractional(double inches, mitcad::LengthDisplay display, const char* expected, int line) {
  const QString got = mitcad::fractionalLengthText(inches * 25.4, display);
  if (got != QString::fromUtf8(expected)) {
    std::fprintf(stderr, "length_units.cpp:%d: %g in is \"%s\", not \"%s\"\n", line, inches,
                 got.toUtf8().constData(), expected);
    ++failures;
  }
}

#define EXPECT_INCHES(inches, expected)                                                                         \
  expectFractional(inches, mitcad::LengthDisplay::FractionalInches, expected, __LINE__)
#define EXPECT_FEET(inches, expected) expectFractional(inches, mitcad::LengthDisplay::FeetInches, expected, __LINE__)

void fractionalTests() {
  // The reported length, in each format.
  EXPECT_INCHES(122.5, "122 1/2\"");
  EXPECT_FEET(122.5, "10' 2 1/2\"");
  // Fractions in lowest terms, none for whole inches.
  EXPECT_INCHES(1.625, "1 5/8\"");
  EXPECT_INCHES(0.75, "3/4\"");
  EXPECT_INCHES(12.0, "12\"");
  EXPECT_INCHES(0.3, "19/64\"");
  EXPECT_FEET(1.625, "1 5/8\"");
  EXPECT_FEET(0.75, "3/4\"");
  EXPECT_FEET(24.5, "2' 1/2\"");
  EXPECT_FEET(36.0, "3' 0\"");
  // Signs.
  EXPECT_INCHES(-1.625, "-1 5/8\"");
  EXPECT_FEET(-122.5, "-10' 2 1/2\"");
  EXPECT_FEET(-12.0, "-1' 0\"");
  // Zero, and what rounds to it, without a sign.
  EXPECT_INCHES(0.0, "0\"");
  EXPECT_FEET(0.0, "0\"");
  EXPECT_INCHES(-0.001, "0\"");
  EXPECT_FEET(-0.001, "0\"");
  // Rounding to the nearest 1/64 inch, over a whole inch and a whole foot.
  EXPECT_INCHES(1.999, "2\"");
  EXPECT_INCHES(11.999, "12\"");
  EXPECT_FEET(11.999, "1' 0\"");
  EXPECT_FEET(-11.999, "-1' 0\"");
  EXPECT_FEET(11.99, "11 63/64\"");
  EXPECT_FEET(23.999, "2' 0\"");
  EXPECT_INCHES(1.0 + 1.0 / 64.0 + 0.001, "1 1/64\"");
  // Decimal, and lengths that cannot be counted, have no fractional text.
  CHECK(mitcad::fractionalLengthText(3111.5, mitcad::LengthDisplay::Decimal).isEmpty());
  CHECK(mitcad::fractionalLengthText(std::nan(""), mitcad::LengthDisplay::FractionalInches).isEmpty());
  CHECK(mitcad::fractionalLengthText(1e300, mitcad::LengthDisplay::FeetInches).isEmpty());

  // The model's names, and back.
  CHECK(mitcad::lengthDisplayName(mitcad::LengthDisplay::Decimal) == QStringLiteral("decimal"));
  CHECK(mitcad::lengthDisplayName(mitcad::LengthDisplay::FractionalInches) == QStringLiteral("fractional_inches"));
  CHECK(mitcad::lengthDisplayName(mitcad::LengthDisplay::FeetInches) == QStringLiteral("feet_inches"));
  for (const mitcad::LengthDisplay display : {mitcad::LengthDisplay::Decimal, mitcad::LengthDisplay::FractionalInches,
                                              mitcad::LengthDisplay::FeetInches}) {
    CHECK(mitcad::lengthDisplayFromName(mitcad::lengthDisplayName(display)) == display);
  }
  CHECK(mitcad::lengthDisplayFromName(QStringLiteral("eighths")) == mitcad::LengthDisplay::Decimal);
  CHECK(mitcad::lengthDisplayFromName(QString()) == mitcad::LengthDisplay::Decimal);

  // Measure's lengths with the design's display; its unit is not the
  // display's, and areas, volumes and points stay decimals of the unit.
  const mitcad::LengthFormat decimalInches{QStringLiteral("in"), mitcad::LengthDisplay::Decimal};
  const mitcad::LengthFormat fractional{QStringLiteral("in"), mitcad::LengthDisplay::FractionalInches};
  const mitcad::LengthFormat feet{QStringLiteral("mm"), mitcad::LengthDisplay::FeetInches};
  CHECK(mitcad::lengthInUnit(3111.5, decimalInches) == QStringLiteral("122.5 in"));
  CHECK(mitcad::lengthInUnit(3111.5, fractional) == QStringLiteral("122 1/2\""));
  CHECK(mitcad::lengthInUnit(3111.5, feet) == QStringLiteral("10' 2 1/2\""));
  CHECK(mitcad::lengthInUnit(19.05, fractional) == QStringLiteral("3/4\""));
  CHECK(mitcad::lengthInUnit(std::nan(""), fractional) == mitcad::lengthInUnit(std::nan(""), QStringLiteral("in")));
  CHECK(mitcad::areaInUnit(1290.32, fractional) == QString::fromUtf8("2 in²"));
  CHECK(mitcad::volumeInUnit(16387.064, fractional) == QString::fromUtf8("1 in³"));
  CHECK(mitcad::coordinateInUnit(50.8, fractional) == QStringLiteral("2"));
  CHECK(mitcad::coordinateInUnit(50.8, feet) == QStringLiteral("50.8"));
}

} // namespace

// The analysis and inspect readouts (mitcad#3449): a mm design's own words,
// another unit's value in it; curvatures per length.
void readoutTests() {
  const QString mm = QStringLiteral("mm");
  const QString in = QStringLiteral("in");
  CHECK(mitcad::millimetreUnit(mm) && mitcad::millimetreUnit(QString()) && !mitcad::millimetreUnit(in));
  CHECK(mitcad::readoutLength(0.5, mm, QStringLiteral("0.50 mm")) == QStringLiteral("0.50 mm"));
  CHECK(mitcad::readoutLength(0.5, QString(), QStringLiteral("0.50 mm")) == QStringLiteral("0.50 mm"));
  CHECK(mitcad::readoutLength(0.5, in, QStringLiteral("0.50 mm")) == QStringLiteral("0.0197 in"));
  CHECK(mitcad::readoutLength(15.0, QStringLiteral("cm"), QStringLiteral("15 mm")) == QStringLiteral("1.5 cm"));
  CHECK(mitcad::readoutArea(1290.32, in, QString::fromUtf8("1290.3 mm²")) == QString::fromUtf8("2 in²"));
  CHECK(mitcad::readoutArea(1290.32, mm, QString::fromUtf8("1290.3 mm²")) == QString::fromUtf8("1290.3 mm²"));
  CHECK(mitcad::readoutCoordinate(50.8, in, QStringLiteral("50.80")) == QStringLiteral("2"));
  CHECK(mitcad::readoutCoordinate(50.8, mm, QStringLiteral("50.80")) == QStringLiteral("50.80"));
  CHECK(std::abs(mitcad::curvatureInUnit(0.2, 1, in) - 5.08) < 1e-9);
  CHECK(std::abs(mitcad::curvatureInUnit(0.04, 2, in) - 25.8064) < 1e-9);
  CHECK(mitcad::curvatureInUnit(0.2, 1, mm) == 0.2);
}

// Measure's signed components (mitcad#3551): the sign kept, never "-0", a
// retained component too small for the usual decimals shown with more, in
// decimal units and with fractional inches; below 1e-6 mm a zero.
void componentTests() {
  const mitcad::LengthFormat mm{QStringLiteral("mm"), mitcad::LengthDisplay::Decimal};
  const mitcad::LengthFormat in{QStringLiteral("in"), mitcad::LengthDisplay::Decimal};
  const mitcad::LengthFormat fractional{QStringLiteral("in"), mitcad::LengthDisplay::FractionalInches};
  CHECK(mitcad::componentLengthInUnit(30.0, mm) == QStringLiteral("30 mm"));
  CHECK(mitcad::componentLengthInUnit(-20.0, mm) == QStringLiteral("-20 mm"));
  CHECK(mitcad::componentLengthInUnit(-10.0, mm) == QStringLiteral("-10 mm"));
  // Rounded to zero by three decimals: more, the sign kept.
  CHECK(mitcad::componentLengthInUnit(0.0004, mm) == QStringLiteral("0.0004 mm"));
  CHECK(mitcad::componentLengthInUnit(-0.0004, mm) == QStringLiteral("-0.0004 mm"));
  CHECK(mitcad::componentLengthInUnit(0.000002, mm) == QStringLiteral("0.000002 mm"));
  // Below what is kept: zero, never "-0".
  CHECK(mitcad::componentLengthInUnit(-0.0000004, mm) == QStringLiteral("0 mm"));
  CHECK(mitcad::componentLengthInUnit(-0.0, mm) == QStringLiteral("0 mm"));
  // A unit of four decimals: 0.001 mm is 0.0000394 in.
  CHECK(mitcad::componentLengthInUnit(-0.001, in) == QStringLiteral("-0.00004 in"));
  CHECK(mitcad::componentLengthInUnit(25.4, in) == QStringLiteral("1 in"));
  // Fractional inches: whole 64ths as the design shows them, a component
  // under half a 64th in decimals of an inch.
  CHECK(mitcad::componentLengthInUnit(-12.7, fractional) == QStringLiteral("-1/2\""));
  CHECK(mitcad::componentLengthInUnit(0.01016, fractional) == QStringLiteral("0.0004 in"));
  CHECK(mitcad::componentLengthInUnit(-0.01016, fractional) == QStringLiteral("-0.0004 in"));
  CHECK(mitcad::componentLengthInUnit(0.0, fractional) == QStringLiteral("0\""));
}

int lengthUnitsTests() {
  componentTests();
  sizeTests();
  niceTests();
  defaultTests();
  shownTests();
  fieldTests();
  sameLengthTests();
  readoutTests();
  fractionalTests();
  return failures;
}
MITCAD_UNIT_TEST(lengthUnitsTests);
