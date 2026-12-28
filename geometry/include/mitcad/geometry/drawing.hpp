// SPDX-License-Identifier: MIT
#pragma once

// Drawings (mitcad#471): the edges of bodies seen along a view with hidden
// lines removed, and the round holes a drawing dimensions and tabulates.
// Lengths are millimetres; angles radians.
//
// A view looks at the shapes from far away along -toward_eye (an
// orthographic projection). Its 2D coordinates are those of the plane at
// right angles to toward_eye through the model origin: x along x_axis, y
// along toward_eye x x_axis. The projection is OCCT's hidden line removal:
// HLRBRep_Algo on the exact B-rep (lines and circles stay lines and arcs,
// B-splines and Bézier curves come as their B-splines, other curves as
// B-splines within 1e-6 mm, each with a polyline of it too; mitcad#853),
// or HLRBRep_PolyAlgo on a triangulation
// of copies of the shapes when the exact one is not asked for or fails, or
// on the quick path (DrawingViewSpec::quick). The polygonal algorithm's
// segments are joined end to end and drawn as lines and arcs where they
// follow one within the triangulation's deviation (mitcad#962). Both work
// on copies of the shapes whose edges between faces that meet tangentially
// (within 0.001 rad) are marked so, as are seams and edges between faces of
// one surface (mitcad#1438): the algorithms go by that mark, which edges of
// later fillets, booleans and imports lack. The shapes are not modified.

#include <array>
#include <cstddef>
#include <optional>
#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

using Point2 = std::array<double, 2>;

// A plane cutting a section view: what lies on its normal side goes (Section
// Analysis' cut, analysis::clip), and the view looks along -normal at the
// cut, so toward_eye must be the normal.
struct DrawingSection {
  gp_Pnt origin;
  gp_Dir normal;
};

// A section limited to the line drawn on its parent view (mitcad#2479):
// only what lies on the plane's normal side with its distance from the
// plane's origin along `along` (in the plane: the line's direction)
// between `from` and `to` goes, and only that part of the plane is cut
// (analysis::clip_within, analysis::section_within).
struct DrawingSectionBound {
  gp_Dir along;
  double from = 0.0;
  double to = 0.0;
};

// A section whose cutting line on its parent view has more than one leg
// (mitcad#3954), with DrawingViewSpec::section its first leg's plane. The
// view looks along that plane's normal at every leg's cut.
//
// Offset: cutting legs parallel to the first, joined by jogs across them.
// Each leg takes away what lies on the normal side of its plane (`depth`
// along the normal from the section's origin) within its stretch of the
// line (from `from` to `to` along `along`, measured from the section's
// origin; the first leg's start and the last leg's end may be infinite:
// across the whole shape), as DrawingSectionBound does, and its stretch of
// its plane is cut. The jogs are transitions: the lines their faces leave
// across the cut, seen edge on, are not drawn.
//
// Aligned (an angled section): two legs or more (mitcad#6983), each from
// its `start` along `along` with its plane's normal `normal`, meeting the
// next at a bend (through the next one's start along `axis`). Each shows
// what lies between the planes at its bends (through the bend's axis,
// halving the legs' angle), cut by its own plane, then turned about its
// bends into the first leg's plane (the section's), so that its cut shows
// in its true shape. Where the stretches of legs that are not neighbours
// overlap, what lies there is shown by the leg whose plane is nearest, so
// that nothing is shown twice (mitcad_model_base's AlignedCut::leg_of). A
// leg runs from `from` (0) to `to` (its length), measured from its start;
// the first leg's `from` and the last leg's `to` are infinite unless the
// section is limited to its line. The bends' lines across the cut are not
// drawn.
struct DrawingSectionPath {
  enum class Kind { Offset, Aligned };
  Kind kind = Kind::Offset;
  struct Leg {
    double depth = 0.0;
    double from = 0.0;
    double to = 0.0;
  };
  gp_Dir along;
  std::vector<Leg> legs;
  struct AlignedLeg {
    gp_Pnt start;
    gp_Dir along;
    gp_Dir normal;
    double from = 0.0;
    double to = 0.0;
  };
  gp_Dir axis;
  std::vector<AlignedLeg> aligned;
};

// A local section of a view (mitcad#3519): an in-place cut within a closed
// boundary drawn on the view. What lies inside the boundary seen along the
// view and less than `depth` behind the front of the shapes projected
// (their nearest point to the eye, over all the shapes) goes; the faces
// where the plane `depth` behind the front cuts the shapes within the
// boundary are the view's cut faces (analysis::clip_in_region,
// analysis::section_in_region). The rest of the view stays as it is.
// One side of a local section's boundary in the view's coordinates
// (mitcad#3589): a line (`values` from x, y, to x, y), an arc (centre x, y,
// radius, start angle, signed sweep in radians) or a cubic Bézier curve
// (its four points' x, y).
struct DrawingBoundarySide {
  enum class Kind { Line, Arc, Bezier };
  Kind kind = Kind::Line;
  std::vector<double> values;
};

struct DrawingLocalCut {
  // The boundary's corners in the view's coordinates: a closed polygon,
  // the last corner not repeated, its sides not crossing. With `sides`,
  // the points along them.
  std::vector<Point2> boundary;
  // Model millimetres, more than zero.
  double depth = 0.0;
  // The boundary's own sides when it is not straight (mitcad#3589: a
  // freehand line, a spline, lines and arcs drawn in the view), joined end
  // to end; the cut follows them exactly. Empty: `boundary`'s straight
  // sides.
  std::vector<DrawingBoundarySide> sides;
  // Where its plane lies when a model reference sets its depth
  // (mitcad#3854: an edge, an axis or a hole's centre picked on a view
  // looking across this one): millimetres along the view's direction to the
  // eye from the plane through the origin square to it. The cut is made
  // there in place of `depth` behind the front.
  std::optional<double> level;
};

struct DrawingViewSpec {
  gp_Dir toward_eye{0.0, 0.0, 1.0};
  // At right angles to toward_eye.
  gp_Dir x_axis{1.0, 0.0, 0.0};
  // Also the hidden edges (DrawnCurve::visible false).
  bool hidden = false;
  // Also the edges between faces that meet tangentially (DrawnKind::Smooth;
  // without it they are left out). Seams and edges between faces of one
  // surface are never drawn.
  bool smooth = false;
  // The exact algorithm first; false: the polygonal one only.
  bool exact = true;
  // With `exact`: the quick path where the exact algorithm is slow, on
  // shapes with free-form faces (mitcad#962) or with many edges on curves
  // other than lines and conics against many faces (mitcad#1033: their
  // faces times those edges past a limit), or with many pairs of such edges
  // whose lines lie on each other in the view (mitcad#2871: edges on faces
  // seen edge on, as a railing's notches on its posts seen along them):
  // the polygonal algorithm on a triangulation within a 2000th of the shapes' size (the diagonal of
  // their box) and within two thirds of quick_deviation, its lines joined
  // and drawn as lines and arcs where they follow them within one and a
  // half times that, as polylines elsewhere (DrawnView::polygonal), a round
  // edge's runs as the edge's own projected curve (an arc, or a B-spline
  // for a circle seen at an angle and any other round edge; mitcad#4961). It takes only the
  // shapes that need it (mitcad#1671): those slow alone, and with them
  // every shape whose outline in the view overlaps theirs (so hidden
  // lines between them stay right); the others keep the exact algorithm
  // when it is not slow on them together.
  bool quick = false;
  std::optional<DrawingSection> section;
  // With `section`: the part of the plane the section is limited to; the
  // whole plane without it.
  std::optional<DrawingSectionBound> section_bound;
  // With `section`: a cross-section (mitcad#3892, ISO 128-44): only what
  // lies in the plane is drawn, nothing behind it. Each shape's curves are
  // the sides of its cut faces (within `section_bound`; where the plane
  // cuts no solid, the curves where it meets the faces), seen and sharp,
  // lines and arcs staying lines and arcs; its cut faces as a section
  // view's. A shape in `uncut` gives its curves but no cut faces. No
  // hidden-line removal runs: all of it lies in one plane square to the
  // eye. With `section_path` (mitcad#4013): each leg's cut faces within its
  // stretch, in its own plane parallel to the first (an aligned section's
  // second turned into the first's), the lines its transitions draw
  // across the cut left out as a section view's are.
  bool cross_section = false;
  // With `section` and not `cross_section`: how far behind the cut the view
  // shows (mitcad#6983), millimetres above 0. What lies farther behind the
  // plane goes too (within `section_bound`; behind each leg's own plane
  // within its stretch with `section_path`), also of a shape in `uncut`;
  // the cut faces stay as they are. Everything behind the cut without it.
  std::optional<double> section_depth;
  // With `section`: its cutting line's legs when it has more than one
  // (mitcad#3954); `section_bound` is then not used.
  std::optional<DrawingSectionPath> section_path;
  // With `section`: the shapes, by their index among those project_view is
  // given, that the plane leaves whole (mitcad#3135, ISO 128-44: a ball, a
  // pin or a screw cut along its axis is drawn in its outline). They are
  // neither cut nor give cut faces; their edges hide and are hidden as
  // any other shape's. One lying wholly on the side the section takes away
  // is not drawn, as a cut one would not be (mitcad#3228). With
  // `local_cuts` (and no `section`) the shapes the local sections leave
  // whole.
  std::vector<std::size_t> uncut;
  // Without `section`: the view's local sections (mitcad#3519), their
  // boundaries apart. A shape of mesh faces alone is not cut by them.
  std::vector<DrawingLocalCut> local_cuts;
  // The largest distance of a polyline from the curve it stands for.
  double deflection = 0.01;
  // How far the polygonal algorithm's drawn lines may lie from the edges
  // they stand for, in model millimetres, from the view's scale on its
  // sheet (mitcad#1671); 0 when the view has none (its triangulation then
  // follows the shapes' size alone). The triangulation never deviates less
  // than `deflection`.
  double quick_deviation = 0.0;
  // The angle the polygonal algorithm's triangulation may turn through
  // between two chords of a round edge, radians: finer at full size, up to
  // a twelfth of a turn on a view reduced on its sheet
  // (ViewSpec::quick_chord_angle, mitcad#2014).
  double quick_chord_angle = 0.2;
};

enum class DrawnKind { Sharp, Smooth, Outline };

// One projected edge: a line (two points), an arc of a circle counter-
// clockwise from `start` to `end` (a full circle from 0 to 2 pi), a
// polyline, or a B-spline (mitcad#853): `degree`, its full knot vector
// (`poles.size() + degree + 1` knots), `poles` and `weights` (empty when it
// is not rational), from its start to its end, with `points` a polyline of
// it within the deflection.
struct DrawnCurve {
  enum class Type { Line, Arc, Polyline, Spline };
  bool visible = true;
  DrawnKind kind = DrawnKind::Sharp;
  Type type = Type::Line;
  std::vector<Point2> points;
  Point2 center{0.0, 0.0};
  double radius = 0.0;
  double start = 0.0;
  double end = 0.0;
  int degree = 0;
  std::vector<double> knots;
  std::vector<Point2> poles;
  std::vector<double> weights;
  // The shape whose edge it is: its index among those project_view was
  // given (mitcad#1112: a thread's convention replaces only its own
  // body's lines); -1 when not known.
  int source = -1;
};

// The faces a section view's plane cuts, each as its closed loops
// (polylines, the last point not repeated), in view coordinates.
using CutFace = std::vector<std::vector<Point2>>;

struct DrawnView {
  std::vector<DrawnCurve> curves;
  std::vector<CutFace> cuts;
  // The shape each cut face is of, by its index among those project_view
  // was given (mitcad#3135: each body's own hatching); as many as `cuts`.
  std::vector<int> cut_sources;
  // The polygonal algorithm made the view (asked for, or the exact one
  // failed).
  bool polygonal = false;
};

// The edges of the shapes seen along the view. Throws std::runtime_error
// when neither algorithm can project them.
DrawnView project_view(const std::vector<ShapePtr>& shapes, const DrawingViewSpec& spec);

// The polygonal algorithm's segments of one kind as project_view draws
// them (mitcad#962): joined end to end, then lines where they run straight
// within `tolerance`, arcs where at least three of them follow a circle
// within it (each segment's sagitta too, so a polygon's corners are not
// taken for a circle), polylines elsewhere. The curves are visible and
// sharp.
std::vector<DrawnCurve> fit_segments(const std::vector<std::array<Point2, 2>>& segments, double tolerance);

// A round hole: coaxial cylindrical faces with the material all round
// outside them (the pieces of a split cylinder taken together), the
// narrowest the drilled wall. A wider cylinder or a cone that meets it
// end to end on the side it opens to is its counterbore or countersink.
struct RoundHole {
  // The first name of the drilled wall's face; empty when unnamed.
  std::string face;
  // On the axis where the hole opens (the top of a counterbore or a
  // countersink), and the axis direction into the material. A hole open at
  // both ends opens towards +Z, else +Y, else +X.
  gp_Pnt opening;
  gp_Dir direction;
  double diameter = 0.0;
  bool through = false;
  // From the opening to the end of the drilled wall (also of a hole open
  // at both ends).
  double depth = 0.0;
  double cbore_diameter = 0.0; // 0: none
  double cbore_depth = 0.0;
  double csink_diameter = 0.0; // 0: none
  double csink_angle = 0.0;    // the full included angle
};

// The round holes of a shape, in a deterministic geometric order. An end of
// a hole is closed when material lies on its axis within twice its
// diameter beyond it (a flat bottom, a drill point).
std::vector<RoundHole> round_holes(const Shape& shape);

} // namespace mitcad::geometry
