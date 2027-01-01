// SPDX-License-Identifier: MIT
#pragma once

// What the CNC panels and windows say with a length in it, in the design's
// length unit (mitcad#6458, app/COMMANDS.md "The other CNC texts in the
// design's unit"; mitcad#6478, "More CNC texts in the design's unit";
// mitcad#6495, app/command-notes/cnc-refusals-design-unit.md).
// Every length comes in mm, every speed in m/min, as the design and the
// model keep them; with "mm" (or no unit) each text reads as it did before.
// Plain Qt Core, no window.

#include <array>

#include <QJsonObject>
#include <QLocale>
#include <QString>

namespace mitcad::cam {

// An operation panel's Calculate… note, from cam_cutting_calculate's
// answer: "Worked out for Steel 1040: cutting speed 394 ft/min, chip
// load 0.00197 in, power 0.4 kW." and the model's notes, a line each.
QString calculatedText(const QString& material, const QJsonObject& answer, const QString& unit,
                       const QLocale& locale = QLocale::system());

// Why a Chamfer Diameter is refused: not wider than the tool's tip, wider
// than its cone.
QString chamferUnderTipText(double tip, const QString& unit);
QString chamferOverConeText(double diameter, const QString& unit);

// A drilling's fix for a Bottom too deep for its blind holes: the button,
// and the Bottom field's text, which is that depth exactly (a rounded one
// could be too deep again).
QString useBottomText(double bottom, const QString& unit);
QString bottomFieldText(double bottom, const QString& unit);

// A drill made from the size of the panel's holes: the tool's name, and
// what the status bar says of it as tool `number`.
QString madeDrillName(double diameter, const QString& unit);
QString madeDrillStatus(int number, double diameter, double fluteLength, const QString& unit);

// Save as Holder…, over the name's field.
QString holderFromBodyText(double gaugeLength, double diameter, int triangles, const QString& unit,
                           const QLocale& locale = QLocale());
// The Libraries window's holder details: one saved from a body (in this
// design, or in the user's library), and one of the common holders (`holder`
// a row of cam_holders' `holders`).
QString ownHolderText(const QJsonObject& holder, const QString& unit);
QString commonHolderText(const QJsonObject& holder, const QString& unit);

// The toolpath pattern's Spacing and Spacing 2: their tooltips, and why a
// typed one is refused (`label` the field's).
QString copySpacingTooltip(const QString& unit);
QString rowSpacingTooltip(const QString& unit);
QString spacingProblem(const QString& label, const QString& unit);

// The summary under the mill-turn Simulate window: the material left over
// the turned part, over the part by the live tools' cuts, and in 3D (mm³).
enum class LiveCuts { SubSpindle, Face, Plane, Diameter };
QString turnedLeftText(double left, const QString& cut, const QString& unit);
QString liveLeftText(LiveCuts cuts, double left, const QString& cut, const QString& unit);
QString solidLeftText(double left, double gouge, const QString& unit);

// A height on the button of a fix for the heights ("Use Retract %1"), and in
// its field, exactly (mitcad#6478).
QString heightText(double height, const QString& unit);
QString heightFieldText(double height, const QString& unit);
// A height picked in the model, in its field.
QString pickedHeightText(double height, const QString& unit);
// A coordinate of a work zero's machine position in Edit Setup's fields
// (mitcad#6495): every digit in mm, in another unit exactLengthText's.
QString machinePositionText(double coordinate, const QString& unit);
// New Setup's fixed stock size and Top Offset taken from around the bodies,
// to 0.01 mm in every unit.
QString stockSizeText(double size, const QString& unit);
// New Setup's Round bar (GitHub #2061) taken from the bodies' box: the
// smallest bar, to 0.01 mm, that holds a box of `size` (mm, along the work X,
// Y and Z) along the work axis `axis` ("x", "y", "z": upright) with the box in
// its middle, and how far the box's top then is under the bar's.
struct RoundBar {
  double diameter = 0.0;
  double length = 0.0;
  double topOffset = 0.0;
};
RoundBar smallestRoundBar(const std::array<double, 3>& size, const QString& axis);
// Origin Z's tooltip, with an example of about 50 mm.
QString originZTooltip(const QString& unit);

// The panel's drill is `over` its holes of diameter `hole`.
QString drillOverText(double over, double hole, const QString& unit);
// A diameter or a depth in Make Hole Operations' table, without its unit.
QString holeSizeText(double size, const QString& unit);
// The name of a tool the model makes for the holes ("6 mm drill (made,
// check)"): what the machine gets it as.
QString madeToolName(const QString& english, const QString& unit);

// Turning's Surface Speed, kept in m/min and shown and typed in ft/min in a
// design in inches, feet, yards or mils: its label and tooltip, a kept speed
// in the field, and the field's number in m/min. Both to six decimals, so a
// speed left as shown stays what it was. `drill`: a Turn Drill's speed, at
// its drill's diameter.
QString surfaceSpeedLabel(const QString& unit);
QString surfaceSpeedTooltip(const QString& unit, bool drill = false);
QString surfaceSpeedFieldText(double metresPerMinute, const QString& unit);
double surfaceSpeedOfField(double value, const QString& unit);
// The field's text as it is kept for another design (Make Default, Repeat),
// in m/min, and back; an expression in the design's parameters too.
QString surfaceSpeedToKeep(const QString& text, const QString& unit);
QString surfaceSpeedKept(const QString& kept, const QString& unit);

// The Cutting Data tab's table is metric in every design: said in a design
// in another unit than the millimeter, empty in a millimeter one.
QString metricTableText(const QString& unit);

} // namespace mitcad::cam
