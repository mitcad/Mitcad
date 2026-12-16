// SPDX-License-Identifier: MIT
#pragma once

// The hatch over Section Analysis' caps (mitcad#382, mitcad#2146): lines
// in the section plane across each cap face, cut at the face's
// triangulation. Plain OCCT, without the view: OcctViewer::setSectionCaps
// draws it, the unit test tests/section_hatch.cpp checks it.

#include <Bnd_Box.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax3.hxx>

namespace mitcad {

// The spacing (mm) of a section's hatch (mitcad#5023): a 150th of the
// diagonal of `shown`, the box of the bodies shown, each whole (as it is
// before the cut), so that every cap of the section, of a small body and
// of a large one alike, gets the same spacing, and moving the plane does
// not change it. 0 for a void or unbounded box (sectionHatch then takes
// its caps' own size).
double sectionHatchSpacing(const Bnd_Box& shown);

// A hatch over the section caps `caps` (faces in `plane`): lines at 45
// degrees to the plane's x axis (135 degrees when `mirrored`), `spacing`
// mm apart on every face (sectionHatchSpacing; 0 takes a 150th of the
// diagonal of `caps` themselves), the k-th line (k + 0.5) spacings across
// from the plane's origin, so that the lines of caps hatched apart (a
// body's on the section worker, another's as the view draws them) lie on
// one grid. The lines lie in the plane itself, not lifted off it
// (mitcad#2146): the view draws them over the caps' fill by the caps'
// polygon offset behind the plane and the layer it draws them in. A
// spacing below a 2000th of the caps' diagonal (not one of
// sectionHatchSpacing of the bodies the caps cut) is held there. Caps
// without any triangulation are meshed at a thousandth of their size;
// among caps with triangulations (a meshed clip's faces, mitcad#4530) a
// face without one is one the view's mesher failed on or gave up on: it
// gets no lines and is not meshed. A null shape when no line crosses a
// cap.
TopoDS_Shape sectionHatch(const TopoDS_Shape& caps, const gp_Ax3& plane, bool mirrored, double spacing);

// The largest distance (mm) of a vertex of `hatch` from `plane`, 0 for a
// null or empty hatch: the section look's log line names it.
double sectionHatchPlaneDistance(const TopoDS_Shape& hatch, const gp_Ax3& plane);

} // namespace mitcad
