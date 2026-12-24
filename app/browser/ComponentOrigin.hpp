// SPDX-License-Identifier: MIT
#pragma once

// The origin of the active component (mitcad#3322, app/COMMANDS.md "The
// active component's origin"): the origin's planes, axes and point that
// Create Sketch and the inputs that take construction geometry pick are
// the active component's own, as the model takes them. They are drawn
// where the active component's first occurrence places them, under
// Isolate its first one the isolation keeps (mitcad#4478; where
// MainWindow::sketchEditOccurrence shows that component's sketches), and
// picked with that occurrence, so that a sketch or a construction plane
// made on one lies where the plane was drawn and clicked. The root's own
// origin stays drawn, pale and not pickable, while another component is
// active. Every component's occurrence row in the Browser has an Origin
// folder whose rows pick that component's origin at that occurrence, and
// whose eye (mitcad#6001) draws that origin there, pale and not picked in
// the view, while the component is not the active one.
//
// Plain Qt Core on the document's structure (DocumentSnapshot), read by
// the unit test component_origin.

#include <QString>
#include <QStringList>

#include "../framework/Selection.hpp"
#include "DocumentSnapshot.hpp"

namespace mitcad::component_origin {

// An origin datum's id: "xy", "xz", "yz", "x", "y", "z" or "origin".
bool isOriginDatum(const QString& uid);
// A plane, axis or point of an origin (of any component).
bool isOriginItem(const SelectionItem& item);

// Whether a component other than the root is active.
bool componentActive(const DocumentSnapshot& snapshot);

// The occurrence the active component's origin belongs to: the one a
// sketch of it without a place of its own is drawn at
// (sketch_place::drawnAt, mitcad#4478): while something is isolated, the
// first shown occurrence the isolation keeps, so that a sketch on an
// origin plane is edited where it will be drawn; else its first shown
// occurrence (DocumentSnapshot::firstOccurrence). Empty while the root is
// active or the component is placed nowhere.
QString originOccurrence(const DocumentSnapshot& snapshot);
// The occurrence the active component's origin is drawn and picked at:
// originOccurrence, as its sketches and construction geometry are drawn,
// when it moves or turns the component. Empty while the root is active,
// the component is placed nowhere, or that occurrence leaves it where it
// is (as a new design's Component1): the origin then drawn and picked at
// the design's origin, as before, the two origins being one.
QString drawnAt(const DocumentSnapshot& snapshot);
// Whether the root's own origin is set aside (drawn pale, its Browser rows
// not selectable): the active component's is drawn elsewhere (drawnAt).
bool rootOriginAside(const DocumentSnapshot& snapshot);
// Whether the view draws a component's origin at an occurrence: the
// active component's, at originOccurrence.
bool drawnFor(const DocumentSnapshot& snapshot, const QString& component, const QString& occurrence);
// Whether the view draws a component's origin at an occurrence by the
// eye of that occurrence's Origin folder (mitcad#6001): the eye on
// (DocumentSnapshot::occurrenceOrigins), the component not the active one
// (whose origin is drawn as drawnFor says, whatever its eye), View › Show
// › Origins (also in the occurrences on its path), the root's Origin
// folder's light bulb, the component's own origins shown
// (Folder::Origins), the occurrence and those above it shown, and inside
// the isolation. Drawn pale where the occurrence places it, not picked in
// the view; its Origin folder's rows in the Browser pick as before.
bool drawnByEye(const DocumentSnapshot& snapshot, const QString& component, const QString& occurrence);
// The occurrences whose component's origin the view draws by their eyes
// (drawnByEye), depth first in the Browser's order.
QStringList eyeDrawnOccurrences(const DocumentSnapshot& snapshot);

// The component whose origin an origin item is: the active one for an
// item without an occurrence (the model's own meaning of "xy" and the
// others), else the component its occurrence path leads to; empty for an
// item that is no origin item or a path that leads nowhere.
QString originComponent(const DocumentSnapshot& snapshot, const SelectionItem& item);

// Whether an origin item is the active component's own origin (at any of
// its occurrences): what every input takes as it is.
bool ownOrigin(const DocumentSnapshot& snapshot, const SelectionItem& item);

// Why a command's input does not take an origin item (empty when it
// does): the origin of another component than the active one, picked from
// that component's Origin folder in the Browser. The model reads an origin
// datum in the component of the feature that uses it, so it would be the
// active component's own; Create Sketch links such a plane instead
// (sketch.create's `occurrence`).
QString foreignOriginRefusal(const DocumentSnapshot& snapshot, const SelectionItem& item);

// The name of the occurrence a path names ("A:1"), the root's component
// name for an empty path or one that leads nowhere.
QString occurrenceName(const DocumentSnapshot& snapshot, const QString& path);

// The joint family's origins (mitcad#6000, InputDef::takesOtherOrigins):
// Joint's Origin A and B and Direction A and B, As-Built Joint's Motion
// Origin and its Direction, Constraint's and each Constraint Set row's
// Geometry 1 and 2 relate occurrences, and each side is written as its
// occurrence's path with the origin datum as its geometry, resolved where
// that occurrence places it. Such an input takes another component's
// origin from its Origin folder, and the root's own (an item without an
// occurrence) also while another component is active.

// Why an input does not take an origin item: foreignOriginRefusal for an
// input that does not take another component's origin; for one that does,
// only an origin whose occurrence path leads nowhere is refused.
QString originRefusal(const DocumentSnapshot& snapshot, const SelectionItem& item, bool takesOtherOrigins);

// Whether the root's Origin folder rows are selectable: always, unless the
// root's origin is set aside (rootOriginAside) and the active input takes
// no other component's origin.
bool rootOriginSelectable(const DocumentSnapshot& snapshot, bool takesOtherOrigins);

} // namespace mitcad::component_origin
