// SPDX-License-Identifier: MIT
#pragma once

// Where a component's finished sketch is drawn and picked (mitcad#4455,
// app/COMMANDS.md "A finished sketch stays where it was made"). A
// component placed several times has one sketch, drawn at one of its
// occurrences: the one it was made on (its plane link's `target`, or the
// occurrence sketch mode showed it at, which the main window remembers)
// when that is shown and inside the isolation, else the first occurrence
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

} // namespace mitcad::sketch_place
