// SPDX-License-Identifier: MIT
#pragma once

// A shell built as the body less a cavity (mitcad#1233), where the
// geometry kernel's thick solid fails: parts of the body no thicker than
// the wall stay solid. Internal to the geometry library; faceops.cpp's
// shell falls back on it.

#include <chrono>
#include <functional>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <GeomAbs_JoinType.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// `from` (the body, or its outside offset for a closed shell with an
// outside wall) less the cavity of `body` hollowed inside by `thickness`
// with the faces `removed` (indices into `body`) open. The cavity is the
// body's inward offset with the removed faces moved out past the body, so
// that it opens through them; it leaves out:
//   - a plate between two opposite planar faces no further apart than twice
//     the wall, cut off the body before the offset (its faces stay solid);
//   - a curved or tapered part thinner than twice the wall (a kept face
//     near enough to another across the body under at least half of it, and
//     the faces no wider than twice the wall it turns away from convexly: a
//     fin's top and ends, a modelled thread's crests and flanks, not the
//     body's faces beyond them, mitcad#2968), taken away before the offset
//     with the faces round it extended over its root (mitcad#1237); where
//     no face round it can be extended so (a fin whose ends continue the
//     body's sides) and the offset fails, cut off at its root by the
//     surface the faces it stands on lie on (mitcad#1240);
//   - with sharp joins, a part standing on a face along a concave edge where
//     the surfaces, moved the wall into the material, do not meet
//     (unmet_sharp_edges: a ball joined onto a face, no higher than the wall
//     above it), grown from the smaller face across that edge as a thin part
//     is and taken away the same way, with the same check that it changes
//     the body by no more than the wall times its area (mitcad#4369): the
//     part stays solid, the wall under it thicker than given;
//   - with sharp joins, last, where every other way below fails too
//     (splitting thin parts off, taking roundings away, the complete
//     intersection), a part standing at a vertex
//     where the moved surfaces of the faces there have no common point
//     (unmet_sharp_corners: a boss whose foot runs past the side of the face
//     it stands on, its underside beyond that side facing down): grown from
//     a face at the vertex, the smallest first, across the edges where it
//     turns away from its neighbours (convex edges, smooth ones into convex
//     roundings), not across the concave edges it stands on (at least
//     one), reaching no removed face and not every kept face, and taken
//     away with the same volume check (mitcad#4467): the part stays solid;
//   - with sharp joins, after that, where an edge of the body moved with the
//     wall runs backwards (turned_edges: a pad standing on a ball's flat
//     moved out past its outer corner, a wall a little thinner than half the
//     pad), the part standing there grown and taken away as at a corner, the
//     cavity of the rest built, and the part's own hollow built alone (the
//     body less the rest offset with its foot moved out past the rest's
//     wall) and joined to it where what it adds keeps the wall from every
//     kept face (mitcad#5269): the part is hollow, not left solid;
//   - with sharp joins, before that, on an open shell of a body whose kept
//     faces meet one another only along sharp convex edges (at most 24 faces):
//     each kept face's surface moved in by the wall and the removed faces'
//     where they are, every one extended past its face and intersected with
//     every other; the cavity is what lies on the inside of them all, where
//     it keeps the wall from every kept face (mitcad#7296). Its faces may
//     meet along edges the body has not: a face that narrows towards one end
//     (the blunt trailing edge of a wing section lofted into a sharp one)
//     has an inside that ends before the wall does, and from there on the
//     insides of the faces on both its sides meet each other;
//   - the part under a face no further from a removed face than the wall
//     (its offset lies past the removed face, outside the body);
//   - when the offset fails on them, convex roundings tighter than the wall
//     (and the curved faces round them that go with them): the inside of
//     the wall runs past them;
//   - where every other way fails, the parts of the faces narrower than the
//     wall beside a concave edge (narrow_beside_concave_edges, mitcad#5367):
//     with sharp joins first only those of the faces the inside of the wall
//     runs past whole (passed_by_sharp_wall, mitcad#6807), on the body as
//     it was before any offset, where the cavity then keeps the wall from
//     the others; else all of them.
// Where the cavity comes nearer than the wall to a face it leaves out, the
// faces its nearest part is offset from go deeper by the difference.
// Where the offset's faces cross each other (the tubes of wall round holes
// nearer to each other than twice the wall), the cavity is the part of the
// offset on the inside of all its faces (mitcad#2968); a result still
// solid further than twice the wall from every face whose wall it has
// (where the void belongs) gives null.
// The faces of `from` keep their names; the cavity's are
// <feature>:offset(<face>) and what is left of a removed face
// <feature>:offset_cap(<face>). The result's notes name the faces the wall
// does not fit under and the faces it runs past.
//
// A failure the geometry kernel raises inside one of the cavity's offsets,
// or a crash inside it, counts as that offset failing: the next of the steps
// above is tried (mitcad#2968).
//
// Where no cavity comes of those steps, the body's cuts along cylinders (a
// bore, a blind hole with a flat floor, a notch: faces on one cylinder with
// the material outside it, at least half round) are filled, and the cavity
// is that of the filled body less each cut's cylinder grown by the wall (its
// floors moved out by the wall; with rounded joins their rims rounded):
// exactly the wall the body's own offset would give, without the geometry
// kernel having to intersect a cut's offset with the offsets of faces it
// shares no edge with (a hole biting into a pad beside it, a notch next to a
// corner, a bore passing near a face: their offsets cross away from any
// common edge, mitcad#2968). Only cuts the filled body less their cylinders
// (running past the body where no floor closes them) gives back exactly are
// filled; the faces of the grown cylinders are named as the inside of the
// wall of the cut's faces. Where the body's own cavity took away roundings
// nowhere wider than the wall, the cuts are filled on the body without them
// first, and on the body with them where that builds nothing (mitcad#6327).
//
// Where that fails too, a body kept only where it meets balls (the spheres
// some of its kept faces lie on, the material inside, no vertex of the body
// outside, none of their faces removed) loses its faces on them, the faces
// round them extended over them, and the cavity is that of the body so
// built kept inside each ball shrunk by the wall (mitcad#4426): the inside
// of the wall of a common part of two solids is the common part of the
// insides of their walls, without the geometry kernel's offset having to
// keep the body's topology where the faces moved in meet along edges the
// body has not (a block whose vertical edges a ball takes away entirely).
// Only where the body so built kept inside the balls is the body; the faces
// of the shrunk balls are named as the inside of the wall of the body's
// faces on them. Not for a ball whose face goes on smoothly into a face that
// bends tighter (its edge rounded, mitcad#7287): extended over the ball's
// face, that one runs inside the ball, so the body is none kept in it.
//
// A step whose hollowed body is not valid counts as that step failing: the
// next one is tried (mitcad#4445). Where none builds a valid one, the first
// invalid result is returned (the shell refuses it as an invalid shape).
//
// Returns null when the geometry kernel cannot build the cavity; throws
// std::runtime_error when the wall fits under no face (the cavity hollows
// nothing and the body has no point further than twice the wall from every
// kept face; with such a point the cavity is wrong and null is returned,
// mitcad#2968).
//
// With `rebuilt_only` (mitcad#5337), only the ways that build the inside of
// the wall with faces meeting along edges the body has not are tried: the
// cuts along cylinders filled, and the body kept inside balls; the cavity of
// the body as it is (its inward offset and the steps round it, each of which
// keeps the body's edges) is not tried. The shell asks for that where an
// edge of the body, moved with the wall, runs backwards and no way of the
// body's own offset can follow it (faceops.cpp, lasting_turned_edge).
ShapePtr shell_by_cavity(const std::string& feature, const Shape& body, const std::set<int>& removed,
                         double thickness, GeomAbs_JoinType join, const Shape& from, bool rebuilt_only = false);

// The part of the body standing on the rest that the cavity grows from the
// kept face `seed` (index into `body`) at a corner whose inside walls do not
// meet (mitcad#4467) or along an edge that runs backwards moved with the wall
// (mitcad#5269): grown across the edges where it turns away from its
// neighbours, not across the concave edges it stands on. Empty where no part
// stands there (it reaches a removed face, takes every kept face, or meets
// the rest along no concave edge). Indices into `body` (mitcad#5337: the
// shell asks it before its offsets).
std::vector<int> standing_part_of(const Shape& body, int seed, const std::set<int>& removed);

// An edge of the body between the kept faces `a` and `b` (indices into the
// body) whose surfaces, moved the wall into the material, do not meet near
// it (mitcad#4369).
struct UnmetSharpEdge {
  TopoDS_Edge edge;
  int a = -1;
  int b = -1;
};

// The edges between two kept faces of `body` (the faces `removed` open), not
// both planar and each on a plane, cylinder, cone, sphere or torus, whose
// surfaces, moved `thickness` into the material, stay further apart than a
// twentieth of the wall from the middle of the edge: a sharp inside of the
// wall has no edge to meet in there (a ball joined onto a face, no higher
// than the wall above it). Defined in faceops.cpp beside the shell's check
// that says so in words (unmet_sharp_corner, mitcad#2968).
std::vector<UnmetSharpEdge> unmet_sharp_edges(const Shape& body, const std::set<int>& removed, double thickness);

// A vertex of the body where the kept faces `faces` (indices into the body)
// meet and their surfaces, moved the wall into the material, have no common
// point near it (mitcad#4467).
struct UnmetSharpCorner {
  TopoDS_Vertex vertex;
  std::vector<int> faces;
};

// The vertices of `body` where three or more kept faces (the faces
// `removed` open) meet, not all planar, whose surfaces, moved `thickness`
// into the material, stay further apart than a twentieth of the wall near
// the vertex: a sharp inside of the wall has no corner to meet in there (a
// boss whose foot runs past the side of the face it stands on: its
// underside there and that face, moved the wall into the material, are
// parallel planes twice the wall apart). Defined in faceops.cpp beside the
// shell's check that says so in words (unmet_sharp_corner, mitcad#2699).
std::vector<UnmetSharpCorner> unmet_sharp_corners(const Shape& body, const std::set<int>& removed,
                                                  double thickness);

// The two kept faces (indices into the body) along each edge of `body` that,
// moved `thickness` into the material with a sharp inside of the wall, runs
// backwards: the corners at its two ends (where three kept faces or more
// meet and their moved surfaces have a common point) come the other way
// round from the edge itself, so the inside of the wall has no such edge (a
// pad's outer corner standing on a ball below a flat beside the pad: moved
// in by the wall it lies past the moved flat). Those that run back furthest
// first. Defined in faceops.cpp beside the shell's refusal that says so in
// words (turned_edge_error, mitcad#5269).
std::vector<std::pair<int, int>> turned_edges(const Shape& body, const std::set<int>& removed, double thickness);

// Notes on the result of a shell of the body (inside, by `thickness`, the
// faces `removed` open) for the body's named faces that have no inside of
// the wall <feature>:offset(<face>) in it: where the inside of the wall is
// further than twice the wall from some of a face, the wall does not fit
// under it and the body is left solid there; else the wall runs past it (a
// rounding or a strip too small for it to follow). Where the inside of the
// wall is nearer than the wall to some of those faces, a note says how thin
// the wall gets beside them. A face of `own` (index into `body`: its own
// inside thickness, mitcad#2443) is measured against that thickness, every
// other face against `thickness` (mitcad#2698: a flange's side whose
// inside a thicker wall of the flange's top fills is not thinner than that
// wall). Faces whose part is no more than the walls asked for, ending on an
// opening, are not named (mitcad#3891): a face whose wall reaches exactly to
// a removed face, and a face whose inside would lie within such a wall (the
// flange's side under a flange top whose wall is the flange's height).
//
// Nothing here decides about the wall, which is built and checked before
// (mitcad#6268): where the geometry kernel cannot measure one of these faces
// (it raises an error, crashes or finds no distance), the wall stays as it
// is and a note says that it could not be measured beside that face, the
// face its place.
void note_missing_walls(const std::string& feature, const Shape& body, const std::set<int>& removed,
                        double thickness, Shape& result, const std::map<int, double>& own = {});

// Where the inside of a face's own wall `wall` thick would lie past a
// removed face of the body (mitcad#2914): the body under `face` (index into
// `body`), along the face's normal into the material, ends first on a
// removed face (an opening) nearer than the wall. `opening` is that removed
// face (index into `body`), `depth` the least such depth of the body (the
// wall reaches `wall - depth` through the opening there) and `at` the point
// of the opening where it is least. None where the body is at least `wall`
// deep under the whole face, or where it ends on a kept face first.
struct WallThroughOpening {
  int opening = -1;
  double depth = 0.0;
  gp_Pnt at;
};

std::optional<WallThroughOpening> wall_through_opening(const Shape& body, int face, const std::set<int>& removed,
                                                       double wall);

// Refusal with the source faces as places if the faces of the geometry
// kernel's closed inward offset (one shell) cross each other in several places
// (mitcad#2968): made into
// volumes where they cross, they make at least three, which together hold
// other than the offset's own volume (which counts the overlaps against it).
// A single fold (a rounding's offset where it vanishes) is left alone. The kernel's
// offset of a drum with a ring of radial bores nearer to each other than
// twice the wall comes out so (a tube of wall round each bore, the tubes
// crossing), valid by the shape check, and a shell made of it is wrong.
// Empty where no fault is found or the kernel cannot tell.
std::string offset_crossing_error(const std::string& feature, const Shape& offset);

// Refusal with the source faces as places if the kernel's wall of the body
// (inside, `thickness` thick, the faces `removed` open) has an inside that
// crosses itself (mitcad#2968): where a kept face has another face across
// the material nearer than twice the wall, the point halfway between them is
// nearer than the wall to both and belongs to the wall once: a wall that
// leaves it out, or encloses it twice (the walls of holes nearer to each
// other than twice the wall, each its own tube, the tubes crossing: the
// overlap inside both tubes, which a point classification takes as inside
// the wall and the volume counts twice), is wrong. Cheap: rays from each
// kept face's samples into the material, and at most a few hundred of those
// points counted (how many times the wall's faces wind round each, along a
// ray). Empty where no fault is found or the kernel cannot tell.
std::string open_wall_crossing_error(const Shape& body, const std::set<int>& removed, double thickness,
                                    const TopoDS_Shape& wall);

// Whether the geometry kernel's inward offset of a body (the inside of a
// closed shell's wall) meets the body's own faces anywhere (mitcad#2968): the
// kernel's offset of a block with a hole biting into a pad on its top came
// back valid by the shape check but without the hole's wall, the hole
// running through the void. False where the kernel cannot tell.
bool offset_meets_body(const TopoDS_Shape& body, const TopoDS_Shape& offset);

// What stopped the cavity where it left parts solid (mitcad#4550): the
// primary names of the faces of the parts it took away before an inward
// offset (thin parts, plates' parts, a part beyond an edge or at a corner
// whose inside walls do not meet, the thin parts taken away before the cuts
// along cylinders are filled), and how its last inward offset failed, in
// words ("is not valid", "fails", "crashes", ...). Kept per thread for the
// shell being built: cleared by clear_cavity_stop() before its cavity,
// filled while the cavity runs; the shell's refusal reads it where the
// cavity built nothing. A corner whose faces are among those parts was not
// what stopped the cavity: the parts there were already left solid.
struct CavityStop {
  std::set<std::string> left_solid;
  std::string offset;
  // (mitcad#5367) The first inward offset the kernel built but the checker
  // refuses, null where none was: the shell's refusal places its finding
  // (the offsets of the faces near it do not close up there).
  TopoDS_Shape invalid_offset;
  // (mitcad#6268) The check of a hollowed body that is running, and the
  // first one in which the geometry kernel raised an error (one of the
  // k...Unchecked refusals below; null: none). A crash that comes back past
  // the cavity leaves the check it was in as the running one.
  const char* checking = nullptr;
  const char* unchecked = nullptr;
};
void clear_cavity_stop();
const CavityStop& cavity_stop();

// (mitcad#6268) The refusals of a wall that was built but that the geometry
// kernel could not check, as it raised an error in the measurement that
// decides about the wall: each names that check, not the offset, which had
// done its work. (The model lists them for the translations: shell.rs,
// GEOMETRY_REFUSALS.)
inline constexpr const char* kOpeningsUnchecked =
    "shell failed; the wall was built, but the geometry kernel raised an error while checking that it leaves the "
    "removed faces open";
inline constexpr const char* kSolidUnchecked =
    "shell failed; the wall was built, but the geometry kernel raised an error while checking that it is a valid "
    "solid";
inline constexpr const char* kKeptFacesUnchecked =
    "shell failed; the wall was built, but the geometry kernel raised an error while checking that it keeps the "
    "other faces of the body whole";
inline constexpr const char* kHollowUnchecked =
    "shell failed; the wall was built, but the geometry kernel raised an error while checking that the body is "
    "hollow inside it";

// A wall refused so. The failure is known: no diagnosis of why an offset
// could fail is put in its place.
struct WallUnchecked : std::runtime_error {
  using std::runtime_error::runtime_error;
};

// Runs `measure`; false where the geometry kernel raises an error in it or
// crashes (`raised`, when given, gets its text; the shell's trace says it
// with `what`). A cancel, a failed allocation and MitCad's own errors go on.
bool kernel_measured(const std::string& what, const std::function<void()>& measure, std::string* raised = nullptr);

// Runs a check that decides about a wall that is built; where the geometry
// kernel raises an error in it, throws WallUnchecked with `refusal` (one of
// the above), the kernel's text in the detail. What the check itself throws
// goes on as it is.
void check_built_wall(const char* refusal, const std::function<void()>& check);

// (mitcad#6070) What the cavities of one shell work out that does not depend
// on the shell type, kept in this thread while one lives: a body with faces
// taken away (a thin or narrow part, roundings), or that they cannot be, and
// how much that changes the body. A refused Sharp shell asks whether Rounded
// builds the wall, whose cavity takes the same parts away from the same body:
// asked for the same faces of the same body, a later cavity is given the
// answer of an earlier one. Within one cavity everything is worked out each
// time it is asked for: the geometry kernel's offset widens the tolerances
// of the body it runs on, and faces that could not be taken away before an
// offset may come away after it. Without a memory, always.
struct CavityKept;
class CavityMemory {
public:
  CavityMemory();
  ~CavityMemory();
  CavityMemory(const CavityMemory&) = delete;
  CavityMemory& operator=(const CavityMemory&) = delete;
  // The next cavity of the shell begins.
  void next_cavity();
  // How often faces were taken away from a body, and how often the answer
  // was known.
  int removals() const;
  int known_removals() const;
  // Whether an inward offset crashed since: the body it ran on is then not
  // used for another cavity.
  bool crashed() const;

private:
  std::unique_ptr<CavityKept> m_kept;
  CavityKept* m_outer;
};

// Whether MITCAD_SHELL_TRACE is set (mitcad#2050): the shell then writes to
// stderr why the geometry kernel's offset failed and where the cavity
// stopped, for a design whose shell fails.
bool shell_tracing();

// Writes "shell trace: <line>" to stderr when shell_tracing().
void shell_trace(const std::string& line);

// Whether the steps' times are written (mitcad#6822): with
// MITCAD_SHELL_TRACE, and with MITCAD_STEP_TIMES the times alone, without
// the rest of the trace, whose checks of every step's shape make the run
// longer than the one it is to explain.
bool step_timing();

// Writes "shell trace: <line>" to stderr when step_timing().
void step_trace(const std::string& line);

// When step_timing() (mitcad#3628): the time a step took, "shell trace:
// step <what>: <seconds> s" (also when it fails: "failed after"), so that a
// shell over a body of thousands of faces (a modelled thread's) shows which
// step takes its time, and so do Replace Face's region and a draft from a
// parting line (mitcad#6822). (mitcad#5467) Also a line as the step begins,
// "shell trace: step <what>: begins", so that a shell that never ends shows
// the step it runs in (the steps begun and not ended).
class TracedStep {
public:
  explicit TracedStep(std::string what);
  TracedStep(const TracedStep&) = delete;
  TracedStep& operator=(const TracedStep&) = delete;
  void done() { m_done = true; }
  ~TracedStep();

private:
  std::string m_what;
  std::chrono::steady_clock::time_point m_start;
  bool m_done = false;
};

// Runs `step` (which returns a value), timed as `what` when the steps are.
template <class Step>
auto traced(const std::string& what, Step&& step) {
  if (!step_timing()) {
    return step();
  }
  TracedStep timer(what);
  auto result = step();
  timer.done();
  return result;
}

// The shell trace kept in memory (mitcad#4427: a test that prints the trace
// of one case only when that case fails, so that the check's log names the
// first failing face without a traced run of its own): while one lives,
// shell_tracing() is true and shell_trace() appends its lines here instead
// of writing them to stderr. One at a time; not nested.
class ShellTraceCapture {
public:
  ShellTraceCapture();
  ~ShellTraceCapture();
  ShellTraceCapture(const ShellTraceCapture&) = delete;
  ShellTraceCapture& operator=(const ShellTraceCapture&) = delete;
  // The lines so far, without the "shell trace: " prefix.
  std::vector<std::string> lines() const;
};

// Writes the shape as <MITCAD_SHELL_DUMP>/shell-<stamp>-<n>-<what>.brep when that
// variable names a folder (mitcad#2462): the geometry kernel's input and
// result of a shell, to take a failure apart outside MitCad.
void shell_dump(const std::string& what, const TopoDS_Shape& shape);

// Whether the wall beside a face, `wall` thick there by the shell, is
// thinner than given where the inside of the wall comes `distance` from the
// face (note_missing_walls, mitcad#3070): by at least a hundredth of the
// wall. A difference smaller than that (the inside of the wall a few
// nanometres nearer beside a tiny rounding or bevel) is no thinning to warn
// about.
bool wall_thinner(double distance, double wall);

// The amounts of the warning that the wall is thinner than given:
// ": down to <thinnest> mm (<shortfall> mm less)", with two decimals, or as
// many more (up to six) as the shortfall needs to show (mitcad#3070: never
// "(0.00 mm less)").
std::string thinning_amounts(double thinnest, double shortfall);

// The refusal in words of a wall `thickness` thick (the largest where faces
// have their own) that holds a point under a removed face farther than that
// from every face kept (mitcad#4257): the wall lies within its thickness of
// the faces kept, so such a point belongs to the opening or the hollow, never
// to the wall. The geometry kernel's wall of a prism whose side is a surface
// of extrusion, notched at its removed top, came back valid with the top
// rebuilt across the opening and no inside wall along the notch. The points:
// a grid over each removed face, a quarter of the thickness inside the body.
// A point the kernel's classifier puts in the wall where no face of the wall
// lies near the opening over it is misjudged and does not count (mitcad#7190).
// Empty where no such point is found. The message is kClosedOverOpening, with
// the removed face painted (mitcad#6761).
inline constexpr const char* kClosedOverOpening =
    "shell failed; the wall comes out closed over the opening of a removed face instead of leaving it open";
std::string closed_opening_error(const Shape& body, const std::set<int>& removed, double thickness,
                                 const TopoDS_Shape& wall);

// The refusal in words, with the faces painted, of a wall of the body (the
// faces `removed` open) whose inside runs through kept faces that have no
// inside of the wall of their own (mitcad#6133): the wall is broken there,
// not only thin. The geometry kernel's wall of a tray with a round notch
// across its rounded rim left the notch's inside out, the inside of the top
// running on through the notch, valid by the shape check. The faces beside a
// removed face are not judged: the inside of the wall may end at them, on
// the opening. Empty where there are none, or the kernel cannot tell.
std::string wall_through_faces_error(const std::string& feature, const Shape& body, const std::set<int>& removed,
                                     const Shape& wall);

// (mitcad#5367) The kept faces of `body` (by index) narrower than the wall
// `thickness` (every point within half of it of the face's boundary) that
// meet another kept face along a concave edge: an inside wall with rounded
// joins rounds that edge with a tube as wide as the wall, which reaches past
// the face's far edge, so that the face's offset vanishes (the step a plate
// leaves round the foot of a loft standing on it). The geometry kernel's
// offset, which keeps every face, does not close up there; the cavity leaves
// the part of such a face solid (with either join), and the Rounded shell's
// refusal paints them.
std::vector<int> narrow_beside_concave_edges(const Shape& body, const std::set<int>& removed, double thickness);

// (mitcad#6807) Those of `faces` (kept faces of `body`, by index) that the
// inside of a wall `thickness` with sharp joins runs past whole. Along an edge
// where a face turns away from another kept one by the angle a, its inside
// ends the wall times tan(a / 2) in from the edge: a face all of whose points
// lie within that of such an edge has no inside under it (a sliver of a
// loft's end round the ball standing on it). Along a concave edge the inside
// runs on past the edge into the corner, and along a removed face on through
// the opening: a plate's side between a loft leaning out over it and the
// removed bottom keeps its inside, however low the plate is.
std::vector<int> passed_by_sharp_wall(const Shape& body, const std::set<int>& removed,
                                      const std::vector<int>& faces, double thickness);

// (mitcad#5367) The body with the parts of the faces
// narrow_beside_concave_edges finds taken away (grown from them as the thin
// parts are: the step and the plate's sides beside it), the faces round
// them extended over their roots (the loft's side down to the plate's
// bottom), its faces named as those they came from. `shape` is null where
// there are none, or they cannot be taken away (the body would change by
// more than the wall times their area).
//
// (mitcad#6070) How much the body changes is measured here (`measure`), or by
// narrow_parts_gone once the caller has a use for the answer: two booleans of
// the whole body, about a quarter of this step's time on a reported body
// whose wall without the parts then failed all the same.
struct NarrowParts {
  ShapePtr shape;
  // The removed faces' indices in it.
  std::set<int> removed;
  // The parts' faces, indices into the body.
  std::vector<int> parts;
  // How much of the body may go with them (mm3).
  double allowed = 0.0;
};
NarrowParts without_narrow_parts(const Shape& body, const std::set<int>& removed, double thickness,
                                 bool measure = true);
// Whether `narrow.shape` is `body` without the parts and nothing more: it
// differs from the body by no more than `narrow.allowed`.
bool narrow_parts_gone(const Shape& body, const NarrowParts& narrow);

// (mitcad#5367) The kept faces of `body` (by index) whose offset inward by
// the wall `thickness` vanishes: narrower than the wall (every point within
// half of it of the face's boundary) or curving away from the outside more
// tightly than the wall somewhere (a convex rounding of a smaller radius).
// The geometry kernel's offset keeps every face, so where one vanishes its
// offset faces do not close up; a Rounded wall refused so without a place
// paints them. Empty where there are none, or every kept face is so.
std::vector<int> vanishing_in_wall(const Shape& body, const std::set<int>& removed, double thickness);

// (mitcad#7190) Whether every kept face of `body` (not `removed`) is a
// rounding that closes up under an inside wall of `thickness`: it curves away
// from the outside no wider than the wall all over, and its inside shrinks to
// nothing. Such a wall has no inside at all: no way of the shell builds it.
// Ends at the first face that has one. False where no face is kept.
bool every_inside_vanishes(const Shape& body, const std::set<int>& removed, double thickness);

// (mitcad#7190) The kept faces of `body` (by index) that curve away from the
// outside more tightly than the wall `thickness` somewhere: the roundings the
// cavity takes away where its offset fails with them.
std::vector<int> roundings_tighter_than_wall(const Shape& body, const std::set<int>& removed, double thickness);

} // namespace mitcad::geometry::detail
