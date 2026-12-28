// SPDX-License-Identifier: MIT
#pragma once

// The curve of a contour walked over a face, on the face exactly (mitcad#7003).

#include <Geom_BSplineCurve.hxx>
#include <Standard_Handle.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>

namespace mitcad::geometry::detail {

// The contour the edge `walked` follows on `face` (its curve there is the
// edge's on the face's surface), as a cubic B-spline through points put
// exactly where the surface's own normal, du x dv, makes the angle with
// `direction` whose cosine is `lean`: 0 for a silhouette. Points are added
// where the curve runs farther than 0.0000001 mm (the kernel's tolerance)
// from the contour between two of them. It starts and ends where `walked`
// does. OCCT's outline edges are within a ten-thousandth of the contour's
// size of it (up to 0.1 mm), too far from the face for what cuts it along
// the curve: a surface drafted from it at an angle crosses the face beside
// it by the miss divided by the angle's tangent, eleven times the miss at 5
// degrees, and leaves slivers there once that is no longer within the
// edge's tolerance. Null where the
// contour cannot be followed (the face is flat about it, or turns back
// there); the shapes are left as they are.
occ::handle<Geom_BSplineCurve> fitted_isocline(const TopoDS_Face& face, const TopoDS_Edge& walked,
                                               const gp_Dir& direction, double lean);

// The same contour on a torus or another surface of revolution whose axis
// runs along `direction`: exactly a circle about that axis, whole or the arc
// from where `walked` starts to where it ends, running the way it runs. A
// null edge on every other face and where `walked` follows no such circle.
TopoDS_Edge round_isocline(const TopoDS_Face& face, const TopoDS_Edge& walked, const gp_Dir& direction,
                           double lean);

} // namespace mitcad::geometry::detail
