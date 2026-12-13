// SPDX-License-Identifier: MIT
#pragma once

// Where a component's finished sketch is drawn and picked (mitcad#4455,
// app/COMMANDS.md "A finished sketch stays where it was made"). A
// component placed several times has one sketch, drawn at one of its
// occurrences: the one it was made on (its plane link's `target`, or the
// occurrence sketch mode showed it at, which Finish Sketch saves with the
// design, mitcad#4478) when that is shown and inside the isolation, else
// the first occurrence
// that is both, else (nothing of the component shown) the component's
// first occurrence as before, which the view then leaves out (drawnHere).
// The sketch being edited is placed by sketch mode (mitcad#505), not here.
//
// Plain Qt Core on the document's structure (DocumentSnapshot) and the
// isolation, read by the unit test sketch_place.

#include <QString>
#include <QStringList>

#include "../framework/Selection.hpp"
#include "DocumentSnapshot.hpp"

namespace mitcad::sketch_place {

// Whether Isolate leaves an occurrence's component content in view: nothing
// is isolated, the occurrence or one that holds it is isolated, or a body
// at that occurrence is. The root ("") is never left out, as its sketches
// were drawn under any isolation before.
bool inIsolation(const Selection& isolation, const QString& occurrence);

// Whether the view draws a component's sketch at `occurrence`: the root's
// always; another one where the occurrence and every occurrence holding it
// are shown (their eyes) and the isolation keeps it.
bool drawnHere(const DocumentSnapshot& snapshot, const Selection& isolation, const QString& occurrence);

// The occurrence a finished sketch of `component` is drawn at: the first of
// `made` (where it was made, best first) that leads to `component` and is
// drawn there (drawnHere), else the first occurrence of `component` drawn
// there, else DocumentSnapshot::firstOccurrence (not drawn: drawnHere is
// false for it). Empty for the root's sketch and a component placed
// nowhere.
QString drawnAt(const DocumentSnapshot& snapshot, const Selection& isolation, const QString& component,
                const QStringList& made);

// Where a sketch was made, best first (mitcad#4455, mitcad#4478): the
// targets of its links (the timeline's geometry_links: the occurrence its
// component was seen at), then the place saved with the design (the
// timeline's `place`, which Finish Sketch keeps: placeToKeep).
QStringList madeAt(const DocumentSnapshot::Feature& sketch);

// Whether a component is placed more than once in the design (counting
// each occurrence path, also inside hidden occurrences).
bool placedSeveralTimes(const DocumentSnapshot& snapshot, const QString& component);

// The place Finish Sketch saves for a sketch with the design (mitcad#4478,
// the model's set_sketch_place): `editedAt`, where sketch mode showed it,
// for a sketch without links of a component placed several times; empty
// otherwise (a root's sketch, one that its links place, a component placed
// once, where it is drawn anyway), when nothing is to be saved.
QString placeToKeep(const DocumentSnapshot& snapshot, const DocumentSnapshot::Feature& sketch,
                    const QString& editedAt);

} // namespace mitcad::sketch_place
