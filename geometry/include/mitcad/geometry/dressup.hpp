// SPDX-License-Identifier: MIT
#pragma once

// Fillets and chamfers on named edges, in edge sets.
//
// OCCT always extends a selected edge along its tangent chain (the edges
// that continue it smoothly) where the faces at the vertex between them go
// on tangentially; it stops where another sharp edge meets that vertex. A
// set with `tangent_chain` (constant and chord length fillets, chamfers)
// therefore also takes Mitcad's own chain first: every edge that meets one
// of its edges end to end in the same direction (within 0.01 rad) and lies
// between faces at an angle, and so on from those (mitcad#224); where OCCT
// cannot build that, the set takes OCCT's chain alone, with a note. OCCT's
// chain of a fillet stops where its edges turn although the faces go on
// tangentially across a shallow crease, unless the next edge is selected
// (port patch 0180, mitcad#241); the rounding then ends at that vertex, cut
// by the face beyond the crease. A set with `tangent_chain` false whose
// chain reaches an edge that no set selects is built over the whole chain
// and kept over its selected edges only (src/runout_dressup.hpp,
// mitcad#2037): where a selected edge meets the next edge, the rounding or
// bevel ends against the face beyond the vertex, its cross-section there
// carried straight on until it leaves the body (mitcad#2193); where that
// does not build (the faces beyond turn towards the dressup), it runs out
// over that edge, shallower by a depth growing linearly with the length
// along it, gone just before its far vertex; where the next edge is
// shorter than the dressup is wide, or the run-out does not build, it ends
// flat in the plane normal to the edge at the vertex. Those faces are named
// <feature>:face_end(<edge>), <feature>:runout(<edge>) and
// <feature>:runout_end(<vertex>). Constant and chord length fillets and
// chamfers do this; other fillet sizes, and a set where none builds,
// fail with an "unsupported:" message, as do options OCCT lacks (see the
// model's fillet and chamfer features); the importer then falls back to
// the stored body.
//
// The contours go to OCCT in the order the sets list their edges: where two
// roundings of a face narrower than both cannot be one blend, the later
// rides on the earlier one's contact line, and the `.f3d` files' bodies make
// the rounding of the edge listed first the whole one. Where that order
// does not build, the contours are tried once more in the body's order of
// its edges (OCCT's join of roundings over a narrow face depends on which
// end it meets first).
//
// When OCCT's dressup fails at the sizes asked, the same OCCT algorithm is
// tried again on the body with the pieces of its edges merged (a whole
// circle in two arcs between the same faces, on which it fails), then, for
// fillets, with tighter tolerances (knife edges), keeping the names of
// every piece, and last on the body with the strips narrower than the
// import's tolerance of 0.01 at the selected edges' vertices collapsed into
// the one edge they stand for (a band of half a micrometre between two
// chamfers, at whose two vertices two roundings end; mitcad#299). A result that OCCT's checker rejects only where the input
// already was invalid, away from the dressup, is taken as it is.
//
// OCCT builds most roundings and bevels that take a neighbouring face away
// exactly (a radius as large as the face is wide) at their size, the
// pocket's corners where two of them take the walls away included (the
// port's patch 1100, mitcad#1106). A fillet of constant radius whose
// roundings each take a face away along a straight edge between planes
// (the ball rolling on that face's far edge) round a loop of such edges,
// two meeting at each corner as mirror images (a tray's outer top edges
// after its walls were bevelled all across), whose corners OCCT cannot
// join, is built at its size as swept sections mitred at the corners
// (src/mitred_dressup.hpp, mitcad#1118). Where it still fails, a fillet or
// chamfer is built once more with its sizes 1e-3 (relative) smaller, which
// leaves a strip that narrow where the face was; the strip is then removed
// (OCCT's defeaturing extends the faces round it to meet, the dressup's
// face takes its names), and the result has an info, not a warning, that
// it is 0.1 % smaller (Shape::infos). A size that is larger than fits, by
// that little, is refused with the size that fits instead (mitcad#8032).
// When the smaller one fails too and every selected edge is a whole circle between two faces of
// revolution about its axis with straight sections, the dressup is built
// as rings (src/ring_dressup.hpp): its cross-section turned about the
// axis, cut from the body or joined to it, running over any face it meets.
//
// Where OCCT walks a rounding (a ball rolling on a narrow face's far edge,
// a rounding between a plane and a cylinder it does not build in closed
// form), it makes B-spline faces and edges even where they are exactly a
// cylinder, lines and arcs. The new faces whose B-splines are a plane,
// cylinder, cone, sphere or torus within 1e-7 get that surface, and their
// B-spline edges that are lines or circles within it get those curves
// (src/canonical.hpp, mitcad#328), as in the bodies the `.f3d` files
// store: a later rounding along them failed in OCCT's walk on the
// B-splines and builds on the analytic faces.

#include <string>
#include <utility>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// FullRound (mitcad#2279): no values. The set's edges are the two edges
// (or tangent chains) of one face, the middle face; each chain's other
// face is a side face. Its radius is worked out on the body
// (src/full_round.hpp): the circle that touches both side faces and the
// middle face in the section across the edges, the same all along them.
// Both chains are rounded with it, as a constant set, and the middle face
// is gone; its names go onto the rounding's faces.
enum class FilletSize { Constant, ChordLength, Variable, Asymmetric, Spline, FullRound };

// Which edges of its faces a set rounds (Topology, mitcad#8064): all of them,
// the outside (convex) ones or the inside (concave) ones.
enum class FaceEdges { All, Outside, Inside };

// Edges with one size: the named edges and every edge of the named faces, or
// of those only the ones `face_edges` chooses (src/face_sets.hpp). A variable
// set of faces with a start vertex tapers along the faces from that corner.
struct FilletSet {
  std::vector<std::string> edges;
  std::vector<std::string> faces;
  FaceEdges face_edges = FaceEdges::All;
  FilletSize size = FilletSize::Constant;
  double radius = 0.0;  // Constant; Variable: at the start; Asymmetric: the first distance
  double radius2 = 0.0; // Variable: at the end; Asymmetric: the second distance
  double chord = 0.0;   // ChordLength: the width across the fillet
  // Variable: the vertex (name) at the start of the chain; empty for the
  // start of OCCT's spine. Round a closed chain any vertex of it.
  std::string start_vertex;
  // Variable: radii between the ends, (position along the chain from the
  // start, 0 to 1; radius), positions increasing. The radius follows a
  // smooth interpolation of all the radii, level at the ends; round a
  // closed chain (start and end radius equal) a periodic one (mitcad#2972).
  std::vector<std::pair<double, double>> mid;
  // Variable (mitcad#3687): along an open chain the radius follows the
  // natural cubic spline of all the radii by arc length instead (no bend
  // at the ends; straight from the start to the end radius without mid
  // radii). Round a closed chain the law is the periodic one either way.
  bool natural = false;
  // Asymmetric: the face the first distance is measured on; empty for the
  // first face of each edge's name. `flip` takes the edge's other face.
  std::string reference_face;
  bool flip = false;
  // Curvature continuous (G2) cross-sections, shaped by the tangency
  // weight (0.1 to 2; 1 is the default shape). Without `curvature` a
  // weight other than 1 on a constant or chord length set (mitcad#4862)
  // makes its cross-section the conic through the rolling ball's contact
  // points, tangent to both faces, whose middle weight is the weight times
  // the circular arc's (fuller towards the edge's corner above 1), built
  // as asymmetric and G2 sets are; an asymmetric set and a full round take
  // no weight, and on a tangent set a weight of 0 or less is not given
  // (the rolling ball).
  bool curvature = false;
  double weight = 1.0;
  // Curvature continuous: cross-sections of two quartic spans instead of
  // the quintic, the shape of the G2 roundings stored in `.f3d` designs
  // (mitcad#3878); nothing without `curvature`.
  bool two_span = false;
  bool tangent_chain = true;
  // Spline (mitcad#464): the radius a clamped B-spline of the position
  // along the chain (0 at the start vertex, 1 at the other end, by arc
  // length): its full knot vector and control radii, of degree
  // knots.size() - radii.size() - 1 (1 to 3). Not around a closed chain.
  std::vector<double> knots;
  std::vector<double> radii;
};

// A setback distance asked for at a corner (mitcad#3952): the corners a
// fillet or chamfer sets back are a fillet's setback corners (without
// rolling ball corners), its curvature continuous (G2) corners (either
// corner type) and a chamfer's blend corners. Without a list each is set
// back by the worked-out distance: a setback corner 1.5 times the largest
// radius at it, a blend corner twice the largest distance, a G2 corner as
// it is worked out (1.5 times the farthest its roundings' contact lines
// meet on a face, at most 0.9 of its shortest edge, or with setback
// corners 1.5 times the largest radius), the G2 setbacks at both ends of
// an edge then shared out as before.
//
// A listed vertex's distance takes the place of the worked-out one after
// all of them are worked out and shared: the vertices not listed keep
// theirs, never shortened for a listed one, and a listed distance is never
// shortened. Trimming, the patch, its continuity and the names are as
// without the list. Refused in words, nothing built, where a distance is
// not finite and above zero, a vertex is listed twice, is no vertex of the
// body or no corner the feature sets back, the roundings or bevels reach
// past the setback (they meet each other farther from the vertex), an edge
// or a rounding at the vertex is shorter than the setback, or on an edge
// with a listed vertex at either end the setbacks of its two ends leave
// none of it between them (an end without such a corner counts 0); the
// refusal places the vertex, and the edge where one is involved. The
// corner's construction and today's checks of its result follow, and a
// listed corner the result has no patch for is refused too.
struct CornerSetback {
  std::string vertex; // the vertex's name in the body
  double distance = 0.0;
};

// Rounds the edge sets of the body. The new faces are named after `feature`:
//   <feature>:fillet(<edge>)    the rounding along an edge (also the edges
//                               the tangent chain adds)
//   <feature>:corner(<vertex>)  a blend where rounded edges meet
// with the edge and vertex names of the input body. The body's other faces
// keep their names.
//
// Asymmetric and curvature continuous (G2) sets are built from a chamfer:
// its contact lines on the faces stay, and its bevel becomes a surface of
// conic (asymmetric) or quintic (G2; with `two_span` two quartic spans)
// cross-sections tangent to the faces, the G2 ones also following the
// faces' curvature. Their chains must end
// on planar faces or close on themselves, or (G2) meet other rounded edges
// at a vertex where every edge is rounded: there the roundings stop at
// planes across their edges and a curvature continuous patch named
// <feature>:corner(<vertex>) closes the corner, with either corner type
// (mitcad#2332); where an edge at the vertex is not rounded, the chains
// that meet there are rounded apart and meet in a mitre that carries on the
// sharp edge. An asymmetric chain that meets other rounded edges at a
// vertex where every edge is rounded is unsupported.
//
// Without rolling ball corners, a vertex where three or more rounded edges
// meet gets a setback corner: the roundings stop short of the vertex and a
// patch tangent to them and to the faces closes the corner.
//
// `setbacks` (mitcad#3952, CornerSetback above): at each listed vertex the
// roundings stop that far from it instead of the worked-out setback.
ShapePtr fillet(const std::string& feature, const Shape& body, const std::vector<FilletSet>& sets,
                bool rolling_ball_corners = true, const std::vector<CornerSetback>& setbacks = {});

// One constant radius set.
ShapePtr fillet(const std::string& feature, const Shape& body, const std::vector<std::string>& edges,
                double radius);

enum class ChamferType { EqualDistance, TwoDistances, DistanceAngle };

// Two distances and distance-angle chamfers measure `distance` (and the
// angle, from that face) on one face of each edge: the reference face when
// one is named, else the first face of the edge's name, E{<first>|<second>};
// `flip` takes the other face. Without a reference face the face is chosen
// once per tangent chain, on the first edge the set lists that lies in it
// (not per edge, and not on whichever edge of the chain has the lowest
// index), and the geometry kernel measures that face's side along the whole
// chain.
struct ChamferSpec {
  ChamferType type = ChamferType::EqualDistance;
  double distance = 0.0;
  double distance2 = 0.0; // TwoDistances
  double angle = 0.0;     // DistanceAngle, radians
  bool flip = false;
  std::string reference_face;
};

struct ChamferSet {
  std::vector<std::string> edges;
  std::vector<std::string> faces;
  ChamferSpec spec;
  bool tangent_chain = true;
};

// How the vertices where three or more bevelled edges meet are shaped:
// OCCT's own corner face, the bevels continued until they meet (miter: no
// face of its own), or a patch tangent to the bevels and the faces (blend).
enum class ChamferCorner { Chamfer, Miter, Blend };

// Bevels the edge sets; new faces are <feature>:chamfer(<edge>) and
// <feature>:corner(<vertex>). A miter or blend corner type where no corner
// is to be shaped makes the plain chamfer, with a note saying so.
// `setbacks` (mitcad#3952): with blend corners, at each listed vertex the
// bevels stop that far from it instead of the worked-out setback.
ShapePtr chamfer(const std::string& feature, const Shape& body, const std::vector<ChamferSet>& sets,
                 ChamferCorner corner = ChamferCorner::Chamfer, const std::vector<CornerSetback>& setbacks = {});

// One set of edges.
ShapePtr chamfer(const std::string& feature, const Shape& body, const std::vector<std::string>& edges,
                 const ChamferSpec& spec);

// --- Setback distances per corner (mitcad#3952; CornerSetback above)

// The corners the fillet of these sets sets back, each with its
// worked-out setback as the fillet uses it (its cap and the sharing out at
// the two ends of an edge included), in the body's order of the vertices.
// A corner whose patch cannot be built at that setback (an edge shorter than
// it) is listed with it all the same, so that a smaller one can be asked
// for; a vertex where no such corner can be built at all (a face that is
// not planar at a G2 corner) is not listed. Empty for rolling ball corners
// without curvature continuous sets.
std::vector<CornerSetback> fillet_setback_corners(const Shape& body, const std::vector<FilletSet>& sets,
                                                  bool rolling_ball_corners);

// The same for a chamfer's blend corners; empty for the other corner types.
std::vector<CornerSetback> chamfer_setback_corners(const Shape& body, const std::vector<ChamferSet>& sets,
                                                   ChamferCorner corner);

// --- Chamfers that keep the strips they leave (an importer's, mitcad#5849)

// chamfer() above, except where a bevel built at its exact size goes past a
// narrow face and leaves a strip of that face beside it, every such strip at
// least `kept_strip` mm wide: the strips stay, as the exact geometry has
// them, where chamfer() takes them away with the face (mitcad#1783: a
// chamfer about as wide as its face takes all of it). An importer's replay
// asks for it, the file's body keeping such a strip as a face. A chamfer
// that leaves no such strip is chamfer()'s.
ShapePtr chamfer_keeping_strips(const std::string& feature, const Shape& body, const std::vector<ChamferSet>& sets,
                                ChamferCorner corner, const std::vector<CornerSetback>& setbacks, double kept_strip);

// --- Two roundings wider than a narrow face (mitcad#5622)

// Two convex roundings of a strip between parallel faces (the rims of a
// plate) that together reach across it meet on the strip's middle line,
// symmetric about it and alike in either order, at every radius above half
// its width. While one of these lives on this thread, the fillets built on
// it keep the older section between half and the full width instead: the
// later rounding rolls on the earlier one's contact line on the strip,
// lopsided and in the order of the edges (port patch 0016), as the bodies
// stored in `.f3d` designs are built. Each maker of the fillet is told so
// itself (port patch 5622's RideOnContactLines): no global state.
class ContactLineRidesScope {
public:
  ContactLineRidesScope();
  ~ContactLineRidesScope();
  ContactLineRidesScope(const ContactLineRidesScope&) = delete;
  ContactLineRidesScope& operator=(const ContactLineRidesScope&) = delete;

private:
  bool m_previous;
};

// --- An importer's fillets (mitcad#5974)

// A fillet whose result has an edge whose curve ends away from its vertex
// by more than a small share of the fillet's smallest radius fails in
// words (the clean-result check after the kernel). While one of these
// lives on this thread, such a result is kept instead and says so in its
// infos (Shape::infos): the bodies stored in imported files have such
// ends, so an importer's replay keeps the rounding the file has. A result
// left open still fails.
class ImporterFilletScope {
public:
  ImporterFilletScope();
  ~ImporterFilletScope();
  ImporterFilletScope(const ImporterFilletScope&) = delete;
  ImporterFilletScope& operator=(const ImporterFilletScope&) = delete;

private:
  bool m_previous;
};

} // namespace mitcad::geometry
