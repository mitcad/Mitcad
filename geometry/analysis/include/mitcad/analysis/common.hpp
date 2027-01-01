// SPDX-License-Identifier: MIT
#pragma once

// Common types of MitCad's geometry analysis library
// (mitcad_geometry_analysis): physical properties, measurement,
// interference, sections and shape comparison on OCCT shapes.
//
// All lengths are millimetres and angles radians. Functions throw
// mitcad::analysis::Error for input they cannot analyse (for example a
// curved face where a planar one is needed) or when OCCT fails.

#include <cstddef>
#include <functional>
#include <stdexcept>
#include <vector>

#include <GProp_GProps.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

namespace mitcad::analysis {

class Error : public std::runtime_error {
public:
  using std::runtime_error::runtime_error;
};

// Whether a long analysis is to stop: asked between its steps and inside
// them, from the threads it works on too. Once it has said yes it must keep
// saying so. An empty one stops nothing.
using StopAsked = std::function<bool()>;

// An analysis its StopAsked stopped.
class Stopped : public std::runtime_error {
public:
  Stopped() : std::runtime_error("the analysis was stopped") {}
};

struct Vec3 {
  double x = 0.0;
  double y = 0.0;
  double z = 0.0;
};

// Axis-aligned bounding box.
struct Bounds {
  Vec3 min;
  Vec3 max;
  bool empty = true;

  Vec3 size() const { return {max.x - min.x, max.y - min.y, max.z - min.z}; }
};

// Exact bounding box from the geometry (from the triangulation for mesh
// bodies), without the shape tolerances.
Bounds bounds(const TopoDS_Shape& shape);

// The solids of a shape, each oriented so that its volume is positive
// (imported or reversed shapes may be inside out): the volume of
// volume_properties below, as OCCT's fixed rule gets a thin solid's sign
// wrong (mitcad#7449).
TopoDS_Shape oriented_solids(const TopoDS_Shape& shape);

// Volume and surface integrals of a shape (mass, centre, inertia), for
// every volume and area MitCad reports, so that they agree. Each face is
// integrated span by span (mitcad#140): along its boundary curves in the
// parameter space and across the surface, split at the surface's and the
// curves' knots, where the curves cross the surface's knot lines and every
// eighth of a turn of an angle parameter, with fixed Gauss rules exact for
// polynomial pieces (more points for rational and offset geometry, and
// rational spans in quarters). OCCT's own rules miss: the fixed one takes
// at most 61 points across a face and along a boundary curve (a hole
// bounded by a cubic of 132 spans took 141 mm² off its face, mitcad#139; a
// prism over a closed cubic of 200 spans came out 1.4 % small), and the
// adaptive one never refines across a face and drops a span of a boundary
// curve of more than 1953 (a band between helices stored as cubics of 2574
// spans, 0.3 % off its area). Faces reaching to infinity keep OCCT's fixed
// rule; faces without a surface (meshes) are integrated over their
// triangles. The tests' faces of every kind come within 1e-9 (relative) of
// their exact values, and lofts with their shells and offsets within 1e-8
// of a reference: OCCT's adaptive Gauss-Kronrod rule for the curved faces,
// a dense polygon through the boundary curves for the plane ones
// (mitcad#1200, geometry.accurate_volumes). OCCT's own rules, even the
// adaptive ones, integrate along the boundary curves alone: where the
// curves' ends lie apart in the parameter plane (an offset's cap bounded
// by intersection curves of tolerance 8e-5 mm, ends 8.5e-5 mm apart) each
// gap leaves out the strip between it and the face's first parameter, 3e-6
// of a 1 mm shell of a loft; close_gaps here joins them (mitcad#325). A
// face whose surface is joined only C1 inside it (the one side face of a
// loft with Tangent Edges Merge, periodic, and its offsets) is split at
// every knot like any other, an offset's at its basis's: OCCT's default
// rule measured such a loft 11 % low and the 2 mm inside wall of its shell
// negative; the reported volumes and areas of the merged lofts and their
// shells are held within 1e-4 of OCCT's Gauss-Kronrod rule on a copy
// split at their C1 lines and within 5e-3 of a mesh (mitcad#2309,
// geometry.merged_loft_volumes).
//
// Every volume, area, centre and mass MitCad reports comes from here: the
// bodies query, Physical Properties and the mass, the BOM, the print
// estimates, the imports' reports, measured areas and the section caps'
// area (geometry::mass_properties, geometry::faces_area). OCCT's default
// call is left only where a sign or an order is wanted (whether a solid is
// inside out, which piece lies further along) and in
// geometry::fixed_point_properties, which measures as other programs on
// OCCT do, for comparing with them.
//
// Cost: the number of points is fixed by the geometry, not by a tolerance,
// so a body always measures the same. A face takes (pieces across) x
// (pieces along its boundary curves) x points^2 evaluations: a piece per
// span of the surface and the curves (a rational span in 4), an angle
// parameter in at most 1024 steps per stretch, at most 30 points per
// piece. Large bodies are integrated face by face on all cores, and
// geometry::Shape keeps the measures, so a body is measured once. There is
// no time limit with a coarser fallback: a value that depended on the
// machine's load would not be the same twice.
//
// `only_closed`: closed shells only; `skip_shared`: a face shared by two
// shells once.
//
// With MITCAD_IMPORT_TRACE set, a sum that takes over a second writes its
// slowest faces to stderr: their surface's kind, the pieces across and
// along, the boundary points and the surface points evaluated (mitcad#4882).
GProp_GProps volume_properties(const TopoDS_Shape& shape, bool only_closed = false,
                               bool skip_shared = false);
// (surface_properties throws Stopped when `stop` asks, also inside a face.)
GProp_GProps surface_properties(const TopoDS_Shape& shape, bool skip_shared = false, const StopAsked& stop = {});

// Each face's area for sharing out points over a shape (mm²), on all cores:
// a free-form face of many spans by few points in each, near
// surface_properties' area but not to its precision, the others exactly as
// it gives them (mitcad#6072).
std::vector<double> sampling_areas(const std::vector<TopoDS_Face>& faces);

// volume_properties(shape, only_closed) and surface_properties(shape) from
// one pass over the faces (each point of a face evaluated once for both),
// each the same to the last bit as the call alone (mitcad#4882: the
// bodies query and the imports measure both).
struct Measures {
  GProp_GProps volume;
  GProp_GProps surface;
};
Measures volume_and_surface_properties(const TopoDS_Shape& shape, bool only_closed = false);

// A built body's measures before and after its solids are oriented:
// volume_properties(raw), volume_properties(oriented) and
// surface_properties(oriented), each the same to the last bit, from one
// pass over the faces. `oriented` is `raw` with some of its solids reversed
// (BRepLib::OrientClosedSolid): the same faces in the same order, some
// reversed, whose volume integral is the other's negated. The imports
// measured every stored body three times (mitcad#4882: a 225-face body
// took over 30 s). Faces of `raw` not in `oriented` are integrated apart.
struct BodyMeasures {
  GProp_GProps raw_volume;
  GProp_GProps volume;
  GProp_GProps surface;
};
BodyMeasures body_measures(const TopoDS_Shape& raw, const TopoDS_Shape& oriented);

// The volume integral of the faces (each by its orientation) about `at`,
// as volume_properties integrates a shape's faces: the faces of a closed
// shell give its volume about any point; a part of them, the share they
// contribute about `at` (mitcad#235: the volume a change makes, from the
// faces it changed).
GProp_GProps faces_volume(const std::vector<TopoDS_Face>& faces, const gp_Pnt& at);

// The volume the shape's faces bound within their edges' own curves, about
// the mean of its vertices: volume_properties(shape) and, along each edge,
// the strip between the face's curve of it (its pcurve on the surface) and
// the edge's curve, which lie apart by up to the edge's tolerance. Two faces
// that share an edge each have a curve of their own there, so faces taken
// along their pcurves alone leave a gap of the width between the two; with
// the strips they close. For comparing two bodies more closely than such a
// gap times its distance from the vertices' mean (a rounding's face put on
// its torus, mitcad#7186); the geometry kernel's integration has the same
// strips (OCCT port patch 2284, mitcad#2284), but takes one rule of at most
// 61 points over a whole edge. An edge of a tolerance up to 1e-7 mm, one
// without a curve, a degenerated one and one whose curves do not run
// together (SameParameter) has none.
double closed_volume(const TopoDS_Shape& shape);

// How many faces the bodies' volume and surface integrals have integrated
// since the program started: for tests that a body is integrated once
// (mitcad#8051).
std::size_t faces_integrated();

// How many boundary curves of faces those integrals and volume_properties
// have gone along since the program started: for tests that an operation
// measures only what it changed (mitcad#8037).
std::size_t curves_integrated();

} // namespace mitcad::analysis
