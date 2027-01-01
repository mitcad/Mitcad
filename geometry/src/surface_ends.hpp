// SPDX-License-Identifier: MIT
#pragma once

// Whether a surface closes on itself, for the operations that continue a
// face's surface past its ends: one that closes is not continued that way,
// or it would run over itself. Internal to the geometry library.

#include <optional>

#include <Bnd_Box.hxx>
#include <Geom_BoundedSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>

namespace mitcad::geometry::detail {

// Whether the surface closes on itself along u (or v), by its own word or, on
// a B-spline, measured (W-355): IsUClosed and IsVClosed ask the weights of
// the first and the last row of poles to be the same to the last digit, which
// those of a rounding round a whole rim are not, though its ends are 1e-14 mm
// apart. On an extrusion or a revolution the ends of its curve are measured.
bool ends_meet(const occ::handle<Geom_Surface>& surface, bool in_u);

// Whether the curve's two ends are one point, within 1e-6 mm (W-494).
bool ends_meet(const occ::handle<Geom_Curve>& curve);

// A B-spline whose ends meet along u (or v; ends_meet) made to say so: the
// last row's weights become the first one's, from which they differ by
// rounding alone. Without it the kernel makes a face whose ends are two edges
// in one place instead of one seam. After any extension the other way, which
// computes the rows anew. Changes `surface`: a copy of a body's.
void say_closed(const occ::handle<Geom_BoundedSurface>& surface, bool in_u);

// Steps of three operations that ask whether a surface's ends meet, for their
// test (W-492); Replace Face's is continued_face (replace.hpp).

// A parting line's drafted surface continued `reach` past the ends of its
// chain, which runs along u; not where it closes that way (parting_draft.cpp,
// along_chain).
occ::handle<Geom_Surface> chain_surface_continued(const occ::handle<Geom_Surface>& surface, double reach);

// A shell's face moved `by` out of the material and continued `reach` past its
// edges; null where its surface closes (shell_cavity.cpp, moved_beyond).
TopoDS_Face moved_face_beyond(const TopoDS_Face& face, const Bnd_Box& box, double by, double reach);

// How far past the end of the surface of `face`, on which `edge` lies, the
// face `drafted` by `angle` about `neutral` meets it; none where the surface
// closes there and has no end (faceops.cpp, past_free_form_end).
std::optional<double> drafted_past_end(const TopoDS_Edge& edge, const TopoDS_Face& face, const TopoDS_Face& drafted,
                                       const gp_Dir& pull, double angle, const gp_Pln& neutral);

} // namespace mitcad::geometry::detail
