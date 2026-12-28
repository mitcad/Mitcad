// SPDX-License-Identifier: MIT
#pragma once

// The Interference panel's result (mitcad#5423, mitcad#6392,
// app/COMMANDS.md "Interference: ..."): the model's `interference` answer
// (reference/assemblies.md, "Interference checks") as rows of the pairs
// that overlap, the shapes they share, and a warning that names the pairs
// whose overlap could not be computed. Pairs that only overlap where their
// cosmetic threads mate are threaded joints, listed apart (mitcad#6575).
// Plain Qt Core and OCCT shapes: the command (InspectCommands.cpp) and the
// unit tests share it.

#include <array>
#include <functional>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QSet>
#include <QString>
#include <TopoDS_Shape.hxx>

#include "../framework/Command.hpp"
#include "../framework/Selection.hpp"

namespace mitcad {

// The panel's result of `answer`, volumes shown in the design's length unit
// `unit`. `overlapOf` gives the shape of an `analysis_shape` request (a
// listed pair's overlap); a null shape draws nothing. A pair of the
// answer's `uncomputed` is no row: a warning notice names its two bodies as
// the rows name theirs, with both as its places, and the text then never
// says that there is no interference.
//
// With the threads recognised (mitcad#6575, reference/construction-measure.md
// "Threaded joints in the interference check") a row has the volume left
// without the overlap of matching threads, and its shape is what is left.
// Pairs whose threads differ stay rows, the group Thread Mismatches says in
// what ("M10x1 in M10x1.5: pitch"). A pair of the kind `thread` is no
// interference: with `showJoints` a row of the group Threaded Joints, else
// only counted. Why threads could not be compared is a warning notice.
//
// The overlaps the design accepts as meant (mitcad#7242,
// reference/construction-measure.md "Accepted overlaps") are the folded
// group Accepted with their count, each with its note, its limits and its
// state now; they are never drawn. A pair that has grown past what is
// accepted is a row marked Grown. The answer without another pair says how
// many are accepted. The rows offer the commands kAcceptOverlap,
// kEditAcceptedOverlap and kStopAcceptingOverlap
// (Inspection::rowCommands), each with its pair of the answer as subject.
Inspection interferenceInspection(const QJsonObject& answer, const QString& unit,
                                  const std::function<TopoDS_Shape(const QJsonObject& request)>& overlapOf,
                                  bool showJoints = false);

// What the rows of a check over a motion name and show the same way
// (InterferenceMotion.hpp, mitcad#7238).

// The pairs' two sides as the rows name them: each body's name, with its
// occurrence's where another side of that name is placed elsewhere.
std::vector<std::array<QString, 2>> interferenceLabels(const QJsonArray& pairs);

// A pair's side `key` ("a", "b"; its number `side`) for an `analysis_shape`
// request.
QJsonValue interferencePart(const QJsonObject& pair, const QString& key, int side);

// A pair's two bodies, each at the occurrence that places it.
std::array<SelectionItem, 2> interferenceSides(const QJsonObject& pair);

// A row's name, which is its key too: "Door × Pipe", two pairs of the same
// names apart by a number; put into `keys`.
QString interferencePairName(const std::array<QString, 2>& names, QSet<QString>& keys);

// A number of mm³ with three decimals at most.
QString cubicMillimetres(double value);

// A volume as the rows show it, in the design's length unit.
QString interferenceVolume(double volume, const QString& unit);

// The row commands' ids (mitcad#7242).
inline constexpr char kAcceptOverlap[] = "accept_overlap";
inline constexpr char kEditAcceptedOverlap[] = "edit_accepted_overlap";
inline constexpr char kStopAcceptingOverlap[] = "remove_accepted_overlap";

// What the design accepts of a row's pair (its `accepted`, or of a pair
// that has grown `grown.accepted`); empty when nothing.
QJsonObject acceptedOf(const QJsonObject& pair);
// What an accepted overlap (`accepted`) says of itself besides its state:
// its note, how far it may grow, that it is for every placement, and the
// linked design that accepts it.
QString acceptedDetail(const QJsonObject& accepted, const QString& unit);
// In what a pair is more than accepted (`grown`), its volume now shown as
// `volumeNow`: "Grown: accepted 2 mm³, now 3 mm³; accepted 0.02 mm deep, now
// 0.045 mm; at another place".
QString grownDetail(const QJsonObject& grown, const QString& volumeNow, const QString& unit);
// The pair's bodies as the commands take them: {"a", "b"}, each at the
// occurrence that places it, or its uid in the root.
QJsonObject overlapPair(const QJsonObject& pair);

// `answer` with its entries of the bodies `a` and `b` (uids, either way
// round), wherever they are placed, replaced by those of `checked`, an
// answer for these bodies alone: so accepting an overlap in a design of
// many bodies checks these two again and not every pair.
QJsonObject withPairChecked(const QJsonObject& answer, const QString& a, const QString& b,
                            const QJsonObject& checked);

} // namespace mitcad
