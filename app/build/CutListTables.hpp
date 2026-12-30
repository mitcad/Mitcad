// SPDX-License-Identifier: MIT
#pragma once

// The tables of BUILD's lists from the model's answers (the cut list, the
// Sheet Metal list, the Welds list; BuildLists.hpp shows them), in the
// design's length unit (mitcad#4287, GitHub #1455): every length column
// names the unit in its header (`Length (in)`) and shows its values as the
// design shows lengths. Plain Qt Core, read by the unit test list_tables.
//
// The units, by the design's LengthFormat (Manage › Design › Units…):
// - A design in mm with decimal lengths: every table as before (lengths
//   with one decimal, 0.1 mm).
// - Another unit: lengths in it, to about 0.1 mm (cm 2 decimals, m 4, in
//   3, ft 4), trailing zeros left out (`96`, `1.5`).
// - Fractional inches or feet and inches (mitcad#3252): the design's text
//   (`1 1/2"`, `8' 0"`), the header naming `in` or `ft, in`.
// - An inch, foot, mil or yard design, or one shown in fractional inches
//   (imperial): masses in lb, the timber's running length in ft and its
//   volume in board feet, covered and panel areas in ft², a panel's volume
//   in ft³, plates' and sheet parts' areas in in², welds' volumes in in³.
//   A metric design keeps kg, m, m², m³, mm² and mm³.

#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QVector>

#include "../framework/LengthUnits.hpp"
#include "ListTables.hpp"

namespace mitcad::build {

// Whether the lists show imperial quantities (lb, ft, ft², board feet) for
// a design of `units`: an in, ft, mil or yd design, or one shown in
// fractional inches.
bool imperialLists(const LengthFormat& units);

// The unit a length column's header names: the design's unit (`mm` for an
// empty one), `in` for fractional inches, `ft, in` for feet and inches.
QString listLengthUnit(const LengthFormat& units);

// The decimals that show a length of `unit` to about 0.1 mm, as the lists
// show lengths in a unit other than mm: cm 2, m 4, in 3, ft 4.
int listLengthDecimals(const QString& unit);

// Whether the lists show lengths as they always did: a design in mm (or an
// empty or unknown unit) with decimal lengths.
bool millimetreLists(const LengthFormat& units);

// A length in mm as the lists show it, without the unit: in a mm design
// with one decimal as the cut list always showed it (`1200.0`), else
// `millimetreText`'s; in another unit to about 0.1 mm without trailing
// zeros (`47.244`); the fractional text with its marks (`47 1/4"`). Empty
// for a length that is not finite.
QString listLengthText(double millimetres, const LengthFormat& units);
QString listLengthText(double millimetres, const LengthFormat& units, const QString& millimetreText);

// The same length with its unit, for a sentence: `3.0 mm`, `0.118 in`,
// `1/8"`.
QString listLengthWithUnit(double millimetres, const LengthFormat& units);

// The words of Build's panels and lists for holes, joinery and an end's cut
// (mitcad#7783, mitcad#7789; docs/ui/words.md, "Values and keys"): sizes in
// the design's unit, kept on one line by nonbreaking spaces (a log line
// takes withPlainSpaces).

// A hole's size: "Ø4.5 mm", with a depth (not NaN) "Ø9.0 × 14.0 mm", in
// fractional inches `Ø3/8" × 1/2"`.
QString holeSizeText(double diameter, double depth, const LengthFormat& units);
// A hole of a reply, {diameter, depth, thread}, no depth: "M8 Ø6.8 × 15.0
// mm", "Ø4.5 mm through".
QString holeText(const QJsonObject& hole, const LengthFormat& units);
// A joinery cut of a reply, {kind, size}, by its visible name: "Half-lap
// 148.0 × 24.0 × 148.0 mm", in fractional inches `Dado 1/2" × 3/16"`.
QString joineryText(const QJsonObject& cut, const LengthFormat& units);
// A reply's `machining`, each entry a hole with its place or a joinery cut:
// "M8 Ø6.8 × 15.0 mm at End A; Half-lap 148.0 × 24.0 × 148.0 mm". Of
// build_cut_list, build_parts and build_preview.
QString machiningText(const QJsonValue& machining, const LengthFormat& units,
                      const QString& separator = QStringLiteral("; "));
// An end's cut, a reply's {angle, tilt}: "45° about +X"; empty for a square
// end.
QString endCutText(const QJsonValue& cut);

// A mass in kg as the lists show it: kg, or lb in an imperial list; three
// decimals. Empty for a value that is no number.
QString listMassText(const QJsonValue& kilograms, const LengthFormat& units);
// The mass's unit: `kg` or `lb`.
QString listMassUnit(const LengthFormat& units);

// A column header naming the list's unit, looked up in the QObject context:
// in a mm list (`unit` mm) the text the lists always showed, `millimetres`
// ("Length (mm)"), so its translations stay; in another unit `pattern`
// ("Length (%1)") with the unit. The caller marks both for lupdate with
// QT_TRANSLATE_NOOP("QObject", ...), where they are looked up.
QString lengthHeader(const QString& unit, const char* millimetres, const char* pattern);
// The same for a mass's header: `kilograms` ("Mass (kg)") in a kg list.
QString massHeader(const QString& unit, const char* kilograms, const char* pattern);

// The kerf typed into the cut list's Kerf field in mm (mitcad#4287): a
// plain number in the design's `unit`, or a number with a length unit
// (`3 mm`, `0.125 in`); a decimal comma reads as a point. None for
// anything else.
std::optional<double> kerfMillimetres(const QString& text, const QString& unit);

// The cut list's tables from `build_cut_list`'s answer: the rows, the
// stock, the other parts. A design with timber (the answer's `timber`,
// mitcad#478) adds the timber columns after the others (material, grade,
// finish, nominal and actual section, running length, volume), a totals
// row, and the stock's size and stock lengths; without timber the tables
// are as before. End cap plates (mitcad#2243), with a frame's plates and
// their holes among them "Plates" (mitcad#7286), and panels (mitcad#2604)
// add a table each when the design has them.
QVector<ListTable> cutListTables(const QJsonObject& answer, const LengthFormat& units = LengthFormat());
// The Sheet Metal list's table from `sheet_metal_list`'s rows
// (mitcad#1980): quantity, component, body, thickness, material, the
// developed blank's width, height and area, its bends, and why a part's
// Flat Pattern cannot be developed.
QVector<ListTable> sheetMetalTables(const QJsonObject& answer, const LengthFormat& units = LengthFormat());
// The Welds list's table from the `welds` query's rows (mitcad#2644): each
// weld's name, type, parts, side, bead, size, welds (or spots), length,
// filler volume and mass, process and why it is not built; then a totals
// row of the built ones' length, volume and mass. No table without welds.
// The cut list and the Bill of Materials carry the same table (their
// answers' `welds`) when the design has welds.
QVector<ListTable> weldsTables(const QJsonArray& welds, const LengthFormat& units = LengthFormat());

} // namespace mitcad::build
