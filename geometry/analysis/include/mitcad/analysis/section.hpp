// SPDX-License-Identifier: MIT
#pragma once

// Planar sections of bodies and the clipped view of section analysis.

#include <array>
#include <cstddef>
#include <string>
#include <vector>

#include "mitcad/analysis/common.hpp"

namespace mitcad::analysis {

// A plane through `origin` with normal `normal` (any length but zero).
struct Plane {
  Vec3 origin;
  Vec3 normal{0.0, 0.0, 1.0};
};

struct Section {
  // Compound of the section edges (the intersection with all faces).
  TopoDS_Shape curves;
  // Compound of the planar faces where the plane cuts the solids, with
  // holes; empty when the shape has no solids.
  TopoDS_Shape faces;
  std::size_t edge_count = 0;
  std::size_t face_count = 0;
  double length = 0.0; // of the curves, mm
  double area = 0.0;   // of the faces, mm^2
  // The inner loops of the faces (mitcad#6051): the openings and passages
  // of the solids the plane passes through, one for each.
  std::size_t hole_count = 0;
};

// Intersects a shape with a plane. A mesh body (faces with triangles and
// no surface) is cut triangle by triangle: one straight edge for each
// triangle the plane crosses, and faces only when its triangles close up
// (mitcad#392: OCCT's booleans crash on faces without a surface). A shape
// mixing mesh faces with faces on surfaces throws Error, and so does one
// where the plane's intersection with a face it crosses failed
// (mitcad#6115): the section would lack that face's curve, and with it
// faces and area. A failed intersection with a face the plane only touches
// changes nothing.
Section section(const TopoDS_Shape& shape, const Plane& plane);

// A face of a clipped shape and what is left of it: its faces in the
// clipped shape, none when it lies wholly on the removed side.
struct ClippedFace {
  TopoDS_Shape face;
  std::vector<TopoDS_Shape> pieces;
};

// An edge or a vertex of a shape that clip's boolean split or made anew,
// and what is left of it: its edges or vertices in the clipped shape
// (mitcad#6991: a closed circle whose own vertex is kept is left as two
// arcs, both pieces of the one circle).
struct ClippedPart {
  TopoDS_Shape part;
  std::vector<TopoDS_Shape> pieces;
};

// The ways clip cuts a shape the plane crosses, tried in this order until
// one works (mitcad#1230): the plain boolean against the slab beyond the
// plane; the same with a fuzzy value (a small multiple of the shape's
// largest tolerance), for a plane that runs along edges and seams of the
// shape (a revolved body cut in its profile's plane); the plain boolean
// with the plane moved by kClipShift along its normal, the baseline
// tolerance, which no one sees.
enum class ClipAttempt { Plain = 1, Fuzzy = 2, Moved = 3 };

// How far the last attempt moves the plane along its normal, mm.
inline constexpr double kClipShift = 1e-6;

// How clip cut the shape: the attempt that worked, its fuzzy value or how
// far it moved the plane (mm; 0 for none), and why the attempts before it
// failed (empty after the plain one). An attempt also fails when the
// intersection of two faces that cross each other did (mitcad#6115), and
// when what it left still reaches beyond the plane (mitcad#6830).
struct ClipReport {
  ClipAttempt attempt = ClipAttempt::Plain;
  double fuzzy = 0.0;
  double shift = 0.0;
  std::string failed;
  // The shape's edges and vertices that are in the clipped shape as other
  // edges and vertices than the shape's own. Those it has as they were, and
  // those cut away, are not listed; the cut's own edges come from none.
  std::vector<ClippedPart> parts;
};

// The shape with the half-space on the normal side of the plane removed,
// as section analysis shows it (the normal points towards the viewer).
// Faces lying on the plane stay whole: the removed half-space only touches
// them. With `faces`, what became of each face of the shape, in TopExp
// order (the caps on the plane come from none), so that the clipped
// shape's faces can keep the shape's names (mitcad#233). A mesh body is
// clipped triangle by triangle: each mesh face's piece is a new mesh face
// (the face itself when the plane removes nothing of it), and a closed
// mesh gets its section faces as planar caps facing along the normal;
// when nothing is removed at all, the result is the shape itself. Other
// shapes the plane does not reach (clip_side) are not cut at all
// (mitcad#438): the result is the shape itself when it lies behind the
// plane (each face its own piece), and an empty compound when it lies
// wholly on the normal side (no face has a piece).
//
// Any other shape is cut by the attempts of ClipAttempt in turn; with
// `report`, how it was cut. When every attempt fails, Error says so with
// each attempt's reason. The shape itself is never changed (the booleans
// leave their inputs as they are).
TopoDS_Shape clip(const TopoDS_Shape& shape, const Plane& plane,
                  std::vector<ClippedFace>* faces = nullptr, ClipReport* report = nullptr);

// clip of a shape whose bounding box `box` the caller has already (bounds(),
// or any box that holds the shape, as clip_side takes it), so that it is
// not measured again (mitcad#3086: Section Analysis keeps each body's box,
// and measuring the optimal box of every face of each body cut again at
// every distance was a good part of a round's time). An empty box is
// measured as clip measures it. The same result as clip otherwise.
TopoDS_Shape clip_in_box(const TopoDS_Shape& shape, const Bounds& box, const Plane& plane,
                         std::vector<ClippedFace>* faces = nullptr, ClipReport* report = nullptr);

// One attempt of clip on a shape with surfaces, whichever side of the
// plane it lies on: the result as clip gives it, or Error when that cut
// fails. For tests of each attempt; clip tries them in turn.
TopoDS_Shape clip_by(const TopoDS_Shape& shape, const Plane& plane, ClipAttempt attempt,
                     std::vector<ClippedFace>* faces = nullptr);

// The signed distances (mm, along the plane's normal) of a box's corners
// from the plane: the least and the greatest. Throws Error for a zero
// normal; both 0 for an empty box.
struct PlaneReach {
  double min = 0.0;
  double max = 0.0;
};
PlaneReach plane_reach(const Bounds& box, const Plane& plane);

// What clip does with a shape whose bounding box is `box` (bounds(), or
// any box that holds the shape): keeps it whole when the box lies behind
// the plane, touching it at most (within Precision::Confusion); removes it
// all when the box lies on the normal side, touching the plane at most;
// cuts it otherwise, and for an empty box. A looser box only cuts more
// shapes, and a cut keeps or removes such a shape whole as well.
enum class ClipSide { Kept, Removed, Cut };
ClipSide clip_side(const Bounds& box, const Plane& plane);

// --- A section limited to a strip of its plane (mitcad#2479) -----------------

// The points of a plane whose distance from the plane's origin along
// `along` (a direction in the plane; any length but zero, its part along
// the normal is left out) lies between `from` and `to` (mm, from < to). A
// drawing's section limited to the line drawn on its parent view: the
// strip runs along the line, across the whole shape the other way.
struct Strip {
  Vec3 along{1.0, 0.0, 0.0};
  double from = 0.0;
  double to = 0.0;
};

// Section within the strip only: the curves and faces where the strip cuts
// the shape. Throws Error for a mesh body (its triangle-by-triangle cut
// knows a whole plane only), a strip without width or a direction along
// the normal.
Section section_within(const TopoDS_Shape& shape, const Plane& plane, const Strip& strip);

// clip limited to the strip: only what lies on the normal side of the
// plane and within the strip goes, the prism of the strip along the
// normal; the rest of the shape stays whole, its faces at the strip's
// edges included. The same attempts in turn as clip; a shape whose box
// lies behind the plane or outside the strip is the shape itself. Throws
// Error for a mesh body, as section_within.
TopoDS_Shape clip_within(const TopoDS_Shape& shape, const Plane& plane, const Strip& strip,
                         ClipReport* report = nullptr);

// --- A section limited to a closed region of its plane (mitcad#3519) --------

// A closed polygon in a plane: its corners (u, v) measured from the plane's
// origin along `u_axis` (a direction in the plane; any length but zero, its
// part along the normal is left out) and along normal x u_axis, the last
// corner not repeated, its sides not crossing. A drawing's local section:
// the boundary drawn on the view, the plane at the cut's depth.
//
// Its sides (mitcad#3589) when they are not straight from corner to corner:
// lines, arcs and cubic Bézier curves in the same (u, v), joined end to end
// (within kRegionJoin), the last ending where the first starts; `corners`
// then the points along them, which the checks use. The region is the area
// they bound exactly.
struct RegionSide {
  enum class Kind { Line, Arc, Bezier };
  Kind kind = Kind::Line;
  // A line's two ends, a Bézier curve's four points.
  std::vector<std::array<double, 2>> points;
  // An arc's: from `start` (radians from u towards v) through the signed
  // `sweep` about `center`.
  std::array<double, 2> center{0.0, 0.0};
  double radius = 0.0;
  double start = 0.0;
  double sweep = 0.0;
};

// How far the ends of a region's neighbouring sides may lie apart, the
// plane's units (mitcad#3589).
constexpr double kRegionJoin = 1e-4;

struct Region {
  Vec3 u_axis{1.0, 0.0, 0.0};
  std::vector<std::array<double, 2>> corners;
  std::vector<RegionSide> sides;
};

// Section within the region only: the curves and faces where the region
// cuts the shape. Throws Error for a mesh body (as section_within), a
// region of fewer than three corners, without area or crossing itself, or
// a direction along the normal.
Section section_in_region(const TopoDS_Shape& shape, const Plane& plane, const Region& region);

// clip limited to the region: only what lies on the normal side of the
// plane and inside the region goes, the prism of the region along the
// normal; the rest of the shape stays whole. The same attempts in turn as
// clip; a shape whose box lies behind the plane or beside the region is
// the shape itself. Throws Error as section_in_region does.
TopoDS_Shape clip_in_region(const TopoDS_Shape& shape, const Plane& plane, const Region& region,
                            ClipReport* report = nullptr);

} // namespace mitcad::analysis
