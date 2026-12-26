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

#include <functional>

#include <QJsonObject>
#include <QString>
#include <TopoDS_Shape.hxx>

#include "../framework/Command.hpp"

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
Inspection interferenceInspection(const QJsonObject& answer, const QString& unit,
                                  const std::function<TopoDS_Shape(const QJsonObject& request)>& overlapOf,
                                  bool showJoints = false);

} // namespace mitcad
