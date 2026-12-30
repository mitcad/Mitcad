// SPDX-License-Identifier: MIT
#pragma once

// The ways of joining two profiles that BUILD's Profile, Profile Frame and
// Connector offer (mitcad#7472; app/command-notes/build-connections.md):
// what the model's answers say of a connection, in words, as notices with
// their places and as its holes' outlines. The candidates themselves are
// the catalog's (BuildCatalog.hpp, forJunction).

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QVector>

#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "../framework/LengthUnits.hpp"

namespace mitcad::build {

struct Part;

// Connection's value for none: the profiles are not joined.
extern const QString kNoConnection;

// The systems a meeting is of, without their grids ("B8", "B6 I5"): a
// `build_junctions` entry's or `build_preview`'s `meets`; empty when
// profiles without a slot system meet, which take no connection.
QString systemsOf(const QJsonObject& meeting);
// Two profiles of this part meeting, as `meets` says it (Profile Frame's
// joints, whose kinds differ: no `kind`); empty without a slot system.
QJsonObject meetingOf(const Part& profile);
// Among these candidates, the one that joins the profiles at a junction
// now (its `connection`); null when it is not among them.
const Part* connectionNow(const QVector<Part>& candidates, const QJsonObject& junction);

// A connection as `build_preview` and the commands answer it:
// {count, parts, holes, warnings, notices, other_end, problem}.

// "Screw M5, 2 × Washer; 3 holes in the profiles: M5 Ø4.2 × 15.0 mm; ...";
// the holes' sizes each once, in the design's unit as the Cut List has them
// (holeText, CutListTables.hpp).
QString connectionText(const QJsonObject& connection, const LengthFormat& units);
// Its warnings as notices, those of `notices` with their places.
QJsonArray connectionNotices(const QJsonObject& connection);
// Its holes' mouths and depths as lines; null without holes.
TopoDS_Shape holeOutlines(const QJsonArray& holes);

} // namespace mitcad::build
