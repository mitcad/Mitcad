// SPDX-License-Identifier: MIT
// What the CNC panels and windows say with a length in it (mitcad#6458, mitcad#6478,
// cam/CamUnitTexts.hpp): each text in a millimetre design as it always read,
// and in an inch design without a millimetre.
#include "UnitTests.hpp"
#include "cam/CamUnitTexts.hpp"
#include "framework/LengthUnits.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QLocale>
#include <QRegularExpression>
#include <QString>

namespace {

namespace cam = mitcad::cam;

int failures = 0;

const QString kMm = QStringLiteral("mm");
const QString kIn = QStringLiteral("in");

// The words are compared: a nonbreaking space between a number and its unit
// (mitcad#6662, held to in camLengthTextsTests) reads as a space.
void expectText(const QString& shown, const char* expected, int line) {
  const QString got = mitcad::withPlainSpaces(shown);
  if (got != QString::fromUtf8(expected)) {
    std::fprintf(stderr, "cam_unit_texts.cpp:%d: \"%s\", not \"%s\"\n", line, got.toUtf8().constData(), expected);
    ++failures;
  }
}

// In inches: the text expected, which has no millimetre and no m/min.
void expectInches(const QString& got, const char* expected, int line) {
  static const QRegularExpression metric(QStringLiteral("\\d\\s*(mm|m/min)"));
  expectText(got, expected, line);
  if (got.contains(metric)) {
    std::fprintf(stderr, "cam_unit_texts.cpp:%d: metric in an inch design: \"%s\"\n", line, got.toUtf8().constData());
    ++failures;
  }
}

#define EXPECT_TEXT(got, expected) expectText((got), expected, __LINE__)
#define EXPECT_INCHES(got, expected) expectInches((got), expected, __LINE__)

void calculatedTests() {
  const QLocale english = QLocale::c();
  const QJsonObject plain{{QStringLiteral("vc"), 120.0}, {QStringLiteral("chip_load"), 0.05}};
  const QString steel = QStringLiteral("Steel 1040");
  EXPECT_TEXT(cam::calculatedText(steel, plain, kMm, english),
              "Worked out for Steel 1040: cutting speed 120.0 m/min, chip load 0.05 mm.");
  EXPECT_TEXT(cam::calculatedText(steel, plain, QString(), english),
              "Worked out for Steel 1040: cutting speed 120.0 m/min, chip load 0.05 mm.");
  EXPECT_INCHES(cam::calculatedText(steel, plain, kIn, english),
                "Worked out for Steel 1040: cutting speed 394 ft/min, chip load 0.00197 in.");
  // A chip load too small for a plain number of three digits.
  const QJsonObject fine{{QStringLiteral("vc"), 120.0}, {QStringLiteral("chip_load"), 0.002}};
  EXPECT_INCHES(cam::calculatedText(steel, fine, kIn, english),
                "Worked out for Steel 1040: cutting speed 394 ft/min, chip load 0.0000787 in.");
  // The power, the shop's numbers and the model's notes under them.
  QJsonObject full = plain;
  full.insert(QStringLiteral("power_kw"), 0.42);
  full.insert(QStringLiteral("shop"), true);
  full.insert(QStringLiteral("notes"),
              QJsonArray{QStringLiteral("The stepdown is held at the flute length, 18 mm."),
                         QStringLiteral("5,000 mm/min is the machine's fastest feed: the chip is thinner than the "
                                        "table's.")});
  EXPECT_TEXT(cam::calculatedText(steel, full, kMm, english),
              "Worked out for Steel 1040: cutting speed 120.0 m/min, chip load 0.05 mm, power 0.4 kW (shop "
              "numbers).\nThe stepdown is held at the flute length, 18 mm.\n5,000 mm/min is the machine's fastest "
              "feed: the chip is thinner than the table's.");
  EXPECT_INCHES(cam::calculatedText(steel, full, kIn, english),
                "Worked out for Steel 1040: cutting speed 394 ft/min, chip load 0.00197 in, power 0.4 kW (shop "
                "numbers).\nThe stepdown is held at the flute length, 0.7087 in.\n196.85 in/min is the machine's "
                "fastest feed: the chip is thinner than the table's.");
}

void drillTests() {
  EXPECT_TEXT(cam::chamferUnderTipText(0.1, kMm), "The chamfer must be wider than the tool's tip (0.1 mm).");
  EXPECT_INCHES(cam::chamferUnderTipText(0.1, kIn), "The chamfer must be wider than the tool's tip (0.0039 in).");
  EXPECT_TEXT(cam::chamferOverConeText(12.0, kMm),
              "The chamfer is wider than the tool's cone (12 mm): pick a bigger tool.");
  EXPECT_INCHES(cam::chamferOverConeText(12.7, kIn),
                "The chamfer is wider than the tool's cone (0.5 in): pick a bigger tool.");
  // The button's depth is rounded, the field's is not: a hair deeper would
  // be too deep for the hole again.
  EXPECT_TEXT(cam::useBottomText(-5.0, kMm), "Use Bottom -5 mm");
  EXPECT_TEXT(cam::bottomFieldText(-5.25, kMm), "-5.25 mm");
  EXPECT_INCHES(cam::useBottomText(-5.0, kIn), "Use Bottom -0.1969 in");
  EXPECT_INCHES(cam::bottomFieldText(-5.0, kIn), "-0.196850394 in");
  EXPECT_INCHES(cam::bottomFieldText(-12.7, kIn), "-0.5 in");
  EXPECT_TEXT(cam::madeDrillName(8.5, kMm), "8.5 mm drill");
  EXPECT_INCHES(cam::madeDrillName(6.35, kIn), "0.25 in drill");
  EXPECT_TEXT(cam::madeDrillStatus(4, 8.5, 30.0, kMm),
              "Made T4, a 8.5 mm drill with 30 mm of flute and a 118° point: check its lengths and holder in the "
              "CNC Libraries window.");
  EXPECT_INCHES(cam::madeDrillStatus(4, 6.35, 25.4, kIn),
                "Made T4, a 0.25 in drill with 1 in of flute and a 118° point: check its lengths and holder in the "
                "CNC Libraries window.");
}

void holderTests() {
  const QLocale english = QLocale::c();
  EXPECT_TEXT(cam::holderFromBodyText(70.0, 50.0, 480, kMm, english),
              "Gauge length 70.00 mm, largest diameter 50.00 mm; its picture is the body (480 triangles). Saved in "
              "your CAM library: a tool whose holder has this name uses it.\n\nName:");
  EXPECT_INCHES(cam::holderFromBodyText(63.5, 50.8, 480, kIn, english),
                "Gauge length 2.5 in, largest diameter 2 in; its picture is the body (480 triangles). Saved in your "
                "CAM library: a tool whose holder has this name uses it.\n\nName:");
  const QJsonObject own{{QStringLiteral("name"), QStringLiteral("Shrink <A>")},
                        {QStringLiteral("library"), QStringLiteral("user")},
                        {QStringLiteral("gauge_length"), 63.5},
                        {QStringLiteral("diameter"), 50.8}};
  EXPECT_TEXT(cam::ownHolderText(own, kMm),
              "<b>Shrink &lt;A&gt;</b><br>Your own holder (in your library), saved from a body.<br>Gauge length 63.5 "
              "mm, diameter 50.8 mm.");
  EXPECT_INCHES(cam::ownHolderText(own, kIn),
                "<b>Shrink &lt;A&gt;</b><br>Your own holder (in your library), saved from a body.<br>Gauge length 2.5 "
                "in, diameter 2 in.");
  // Named without its gauge length here: a standard holder's name has it in
  // mm in every design.
  const QJsonObject common{{QStringLiteral("name"), QStringLiteral("Chuck")},
                           {QStringLiteral("taper"), QStringLiteral("BT40")},
                           {QStringLiteral("system"), QStringLiteral("ER32")},
                           {QStringLiteral("kind"), QStringLiteral("collet_chuck")},
                           {QStringLiteral("gauge_length"), 70.0},
                           {QStringLiteral("grips"), QJsonArray{2.0, 20.0}},
                           {QStringLiteral("nose_length"), 25.4}};
  EXPECT_TEXT(cam::commonHolderText(common, kMm),
              "<b>Chuck</b><br>Taper BT40, ER32 (collet chuck).<br>Gauge length 70 mm; grips 2 to 20 mm; nose 25.4 mm "
              "long.");
  EXPECT_INCHES(cam::commonHolderText(common, kIn),
                "<b>Chuck</b><br>Taper BT40, ER32 (collet chuck).<br>Gauge length 2.7559 in; grips 0.0787 to 0.7874 "
                "in; nose 1 in long.");
}

void patternTests() {
  EXPECT_TEXT(cam::copySpacingTooltip(kMm),
              "From one copy to the next; empty: the stock's size along it plus 10 mm");
  EXPECT_INCHES(cam::copySpacingTooltip(kIn),
                "From one copy to the next; empty: the stock's size along it plus 0.3937 in");
  EXPECT_TEXT(cam::rowSpacingTooltip(kMm), "From one row to the next; empty: the stock's size along it plus 10 mm");
  EXPECT_INCHES(cam::rowSpacingTooltip(kIn),
                "From one row to the next; empty: the stock's size along it plus 0.3937 in");
  EXPECT_TEXT(cam::spacingProblem(QStringLiteral("Spacing"), kMm),
              "Spacing: give a distance more than zero, or leave it empty for the stock's size plus 10 mm.");
  EXPECT_INCHES(cam::spacingProblem(QStringLiteral("Spacing"), kIn),
                "Spacing: give a distance more than zero, or leave it empty for the stock's size plus 0.3937 in.");
}

void leftOverTests() {
  const QString cut = QStringLiteral("No tool cuts into the part.");
  EXPECT_TEXT(cam::turnedLeftText(1.27, cut, kMm),
              "The turned part: at most 1.27 mm of material left over it. No tool cuts into the part.");
  EXPECT_INCHES(cam::turnedLeftText(1.27, cut, kIn),
                "The turned part: at most 0.05 in of material left over it. No tool cuts into the part.");
  EXPECT_TEXT(cam::liveLeftText(cam::LiveCuts::SubSpindle, 1.27, cut, kMm),
              "The live tools on the sub-spindle: at most 1.27 mm left over the part's back. No tool cuts into the "
              "part.");
  EXPECT_INCHES(cam::liveLeftText(cam::LiveCuts::SubSpindle, 1.27, cut, kIn),
                "The live tools on the sub-spindle: at most 0.05 in left over the part's back. No tool cuts into the "
                "part.");
  EXPECT_TEXT(cam::liveLeftText(cam::LiveCuts::Face, 0.0, cut, kMm),
              "The live tools on the face: at most 0 mm left over the part. No tool cuts into the part.");
  EXPECT_INCHES(cam::liveLeftText(cam::LiveCuts::Plane, 1.27, cut, kIn),
                "The live tools on a plane: at most 0.05 in left over the part. No tool cuts into the part.");
  EXPECT_INCHES(cam::liveLeftText(cam::LiveCuts::Diameter, 1.27, cut, kIn),
                "The live tools on the diameter: at most 0.05 in left over the part. No tool cuts into the part.");
  EXPECT_TEXT(cam::solidLeftText(16387.064, 0.0, kMm),
              "In 3D: 16387.064 mm³ left over the part, 0 mm³ of it cut away.");
  EXPECT_INCHES(cam::solidLeftText(16387.064, 0.0, kIn), "In 3D: 1 in³ left over the part, 0 in³ of it cut away.");
}

// The heights' fixes and picks, New Setup's fields and the drills for the
// holes (mitcad#6478).
void heightTests() {
  EXPECT_TEXT(cam::heightText(5.0, kMm), "5 mm");
  EXPECT_INCHES(cam::heightText(5.0, kIn), "0.1969 in");
  // The field's exactly, as Use Bottom's.
  EXPECT_TEXT(cam::heightFieldText(5.25, kMm), "5.25 mm");
  EXPECT_INCHES(cam::heightFieldText(5.0, kIn), "0.196850394 in");
  EXPECT_TEXT(cam::pickedHeightText(-5.08, kMm), "-5.0800 mm");
  EXPECT_INCHES(cam::pickedHeightText(-5.08, kIn), "-0.2 in");
  // Edit Setup's machine position (mitcad#6495): every digit in mm, in
  // inches to 1e-8 mm.
  EXPECT_TEXT(cam::machinePositionText(725.1256789, kMm), "725.1256789 mm");
  EXPECT_TEXT(cam::machinePositionText(-50.8, QString()), "-50.8 mm");
  EXPECT_INCHES(cam::machinePositionText(725.1256789, kIn), "28.548255075 in");
  EXPECT_INCHES(cam::machinePositionText(-50.8, kIn), "-2 in");
  EXPECT_TEXT(cam::stockSizeText(101.6004, kMm), "101.6 mm");
  EXPECT_INCHES(cam::stockSizeText(101.6004, kIn), "4 in");
  // Round bar's start (GitHub #2061): a box 30 x 40 across needs 50, one
  // of 30 x 10 the hundredth over 31.6228, never under it.
  const cam::RoundBar upright = cam::smallestRoundBar({30.0, 40.0, 100.0}, QStringLiteral("z"));
  EXPECT_TEXT(cam::heightFieldText(upright.diameter, kMm), "50 mm");
  EXPECT_TEXT(cam::heightFieldText(upright.length, kMm), "100 mm");
  EXPECT_TEXT(cam::heightFieldText(upright.topOffset, kMm), "0 mm");
  const cam::RoundBar lying = cam::smallestRoundBar({30.0, 40.0, 10.0}, QStringLiteral("y"));
  EXPECT_TEXT(cam::heightFieldText(lying.diameter, kMm), "31.63 mm");
  EXPECT_TEXT(cam::heightFieldText(lying.length, kMm), "40 mm");
  EXPECT_TEXT(cam::heightFieldText(lying.topOffset, kMm), "10.815 mm");
  EXPECT_TEXT(cam::originZTooltip(kMm),
              "The Z the work zero's place has: 0 makes it Z 0; -50 puts Z 0 50 mm in front of it");
  EXPECT_TEXT(cam::originZTooltip(QString()),
              "The Z the work zero's place has: 0 makes it Z 0; -50 puts Z 0 50 mm in front of it");
  EXPECT_INCHES(cam::originZTooltip(kIn),
                "The Z the work zero's place has: 0 makes it Z 0; -2 puts Z 0 2 in in front of it");
}

void holeTests() {
  EXPECT_TEXT(cam::drillOverText(0.5, 6.0, kMm),
              "This drill is 0.5 mm over the Ø6 holes. OK for clearance holes? Tick Accept Oversize.");
  EXPECT_INCHES(cam::drillOverText(0.254, 6.35, kIn),
                "This drill is 0.01 in over the Ø0.25 holes. OK for clearance holes? Tick Accept Oversize.");
  EXPECT_TEXT(cam::holeSizeText(6.35, kMm), "6.35");
  EXPECT_INCHES(cam::holeSizeText(6.35, kIn), "0.25");
  EXPECT_TEXT(cam::madeToolName(QStringLiteral("9 mm spot drill (made, check)"), kMm), "9 mm spot drill (made, check)");
  // A name the design stores keeps ordinary spaces (mitcad#6662).
  if (cam::madeToolName(QStringLiteral("9 mm spot drill (made, check)"), kIn).contains(QChar(0x00A0))) {
    std::fprintf(stderr, "cam_unit_texts.cpp:%d: a nonbreaking space in a tool's name\n", __LINE__);
    ++failures;
  }
  EXPECT_INCHES(cam::madeToolName(QStringLiteral("9 mm spot drill (made, check)"), kIn),
                "0.3543 in spot drill (made, check)");
}

// Turning's Surface Speed: ft/min in an inch design, kept in m/min.
void surfaceSpeedTests() {
  EXPECT_TEXT(cam::surfaceSpeedLabel(kMm), "Surface Speed (m/min)");
  EXPECT_TEXT(cam::surfaceSpeedLabel(QStringLiteral("cm")), "Surface Speed (m/min)");
  EXPECT_INCHES(cam::surfaceSpeedLabel(kIn), "Surface Speed (ft/min)");
  EXPECT_TEXT(cam::surfaceSpeedTooltip(kMm), "Meters per minute at the cut, kept constant as the diameter changes");
  EXPECT_INCHES(cam::surfaceSpeedTooltip(kIn), "Feet per minute at the cut, kept constant as the diameter changes");
  EXPECT_TEXT(cam::surfaceSpeedTooltip(kMm, true), "Meters per minute at the drill's diameter");
  EXPECT_INCHES(cam::surfaceSpeedTooltip(kIn, true), "Feet per minute at the drill's diameter");
  EXPECT_TEXT(cam::surfaceSpeedFieldText(200.0, kMm), "200");
  EXPECT_TEXT(cam::surfaceSpeedFieldText(121.92, kIn), "400");
  EXPECT_TEXT(cam::surfaceSpeedFieldText(120.0, kIn), "393.700787");
  // A speed left as shown is the one kept.
  for (const double speed : {120.0, 121.92, 119.99976, 35.5, 0.125}) {
    if (cam::surfaceSpeedOfField(cam::surfaceSpeedFieldText(speed, kIn).toDouble(), kIn) != speed) {
      std::fprintf(stderr, "cam_unit_texts.cpp: %g m/min does not stay\n", speed);
      ++failures;
    }
  }
  if (cam::surfaceSpeedOfField(200.0, kMm) != 200.0 || cam::surfaceSpeedOfField(400.0, kIn) != 121.92) {
    std::fprintf(stderr, "cam_unit_texts.cpp:%d: a typed surface speed misread\n", __LINE__);
    ++failures;
  }
  // A made default is the same speed in every design.
  EXPECT_TEXT(cam::surfaceSpeedToKeep(QStringLiteral("400"), kIn), "121.92");
  EXPECT_TEXT(cam::surfaceSpeedToKeep(QStringLiteral("120"), kMm), "120");
  EXPECT_TEXT(cam::surfaceSpeedToKeep(QString(), kIn), "");
  EXPECT_TEXT(cam::surfaceSpeedKept(QStringLiteral("121.92"), kIn), "400");
  EXPECT_TEXT(cam::surfaceSpeedKept(QStringLiteral("121.92"), kMm), "121.92");
  EXPECT_TEXT(cam::surfaceSpeedToKeep(QStringLiteral("speed * 2"), kIn), "(speed * 2) * 0.3048");
  EXPECT_TEXT(cam::surfaceSpeedKept(QStringLiteral("speed * 2"), kIn), "(speed * 2) / 0.3048");
  EXPECT_TEXT(cam::surfaceSpeedKept(QStringLiteral("speed * 2"), kMm), "speed * 2");
}

void metricTableTests() {
  EXPECT_TEXT(cam::metricTableText(kMm), "");
  EXPECT_TEXT(cam::metricTableText(QString()), "");
  EXPECT_TEXT(cam::metricTableText(kIn),
              "This table is metric in every design: speeds in m/min, chip loads and feeds in millimeters.");
}

} // namespace

int camUnitTextsTests() {
  failures = 0;
  // Numbers as on every machine; the catalogues are not loaded.
  const QLocale before;
  QLocale::setDefault(QLocale::c());
  calculatedTests();
  drillTests();
  holderTests();
  patternTests();
  leftOverTests();
  heightTests();
  holeTests();
  surfaceSpeedTests();
  metricTableTests();
  QLocale::setDefault(before);
  return failures;
}
MITCAD_UNIT_TEST(camUnitTextsTests);
