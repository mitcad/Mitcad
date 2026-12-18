// SPDX-License-Identifier: MIT
#pragma once

// Check Geometry (mitcad#3113, app/COMMANDS.md "Check Geometry"): the
// model's `check_geometry` query (reference/construction-measure.md, "Check geometry") of the
// picked solid and surface bodies and its answer in words: the result's
// rows (each body's summary, then the findings grouped as invalid geometry,
// openings and warnings, each painted while the pointer is over it and
// framed when clicked), the result area's text and the log's line. Plain
// Qt: the command (InspectCommands.cpp) and the unit tests share it.

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "../framework/Command.hpp"
#include "../framework/Selection.hpp"

namespace mitcad {

// The limits' defaults (the model's own, mm): free edges this far apart are
// a candidate gap; edges shorter and faces narrower are small.
constexpr double kDefaultCheckGap = 1.0;
constexpr double kDefaultCheckSmall = 0.01;
// The most findings a group of the result lists; the others are counted.
constexpr int kCheckGeometryRows = 50;

// The query's `bodies` from the picks: each body once per occurrence, in
// the order first picked ({"body"}, with "occurrence" when one places it);
// a face, edge or vertex picked stands for its body. Other picks are left
// out.
QJsonArray checkGeometryBodies(const Selection& picks);

// The `check_geometry` query of those bodies with the limits (mm).
QJsonObject checkGeometryQuery(const QJsonArray& bodies, double gap, double small, bool intersections);

// A finding in words: what it is ("Open boundary", "Gap between free
// edges", "Small edge", ...) and its measure in the design's unit ("40 mm
// round", "0.05 mm to 0.08 mm", "0.005 mm long"; what it is about counted,
// "2 faces", for the kinds without a measure). Never a topological name
// nor the kernel's status names.
QString checkFindingTitle(const QJsonObject& finding);
QString checkFindingMeasure(const QJsonObject& finding, const QString& unit);

// The link a click on a finding's row activates: the box around what it is
// about, a little larger ("box:x0,y0,z0,x1,y1,z1"); empty without one.
QString checkFindingLink(const QJsonObject& finding);

// The result's rows (Inspection::values and groups): per body its summary
// ("Solid, valid: no findings", "Surface body: 1 opening"), then a group
// per severity that has findings (*Invalid geometry*, *Openings*,
// *Warnings*), each finding a row named by what it is and its number in
// the group ("Small edge 1"), its value its measure and, with several
// bodies, its body; its places painted while the pointer is over it, a
// click framing it (checkFindingLink), its tip the kernel's status names
// where it has them. At most kCheckGeometryRows per group, then a row of
// the others' count.
void checkGeometryRows(const QJsonObject& answer, const QString& unit, Inspection& result);

// The result area as text (the panel's state for live MCP, and a panel
// without rows): the limits, each body's summary and the findings in the
// rows' words.
QString checkGeometryText(const QJsonObject& answer, const QString& unit);

// The log's words (UI tests): "invalid 0, opening 1, warning 0; Body1
// surface: opening 1" ("…; Body1 solid: none" for a clean body; a body the
// kernel's checker finds invalid "Body1 solid, checker invalid: …"), bodies
// separated by "; ".
QString checkGeometryLog(const QJsonObject& answer);

} // namespace mitcad
