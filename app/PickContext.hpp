// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <functional>
#include <string>

#include <AIS_InteractiveContext.hxx>
#include <SelectMgr_EntityOwner.hxx>
#include <V3d_Viewer.hxx>

namespace mitcad {

// Pick widths in logical pixels: the whole width of the square around the
// cursor in which an entity is found (OCCT's sensitivity plus its custom
// tolerance). Edges and vertices are thin targets and get more room than
// faces (mitcad#29).
constexpr int kPickTolerance = 4;      // added to every entity's sensitivity
constexpr int kFaceSensitivity = 2;    // faces, bodies, profiles, planes
constexpr int kEdgeSensitivity = 8;    // edges and curves: 12 in all, 6 pixels on each side
constexpr int kVertexSensitivity = 12; // vertices and points: 16 in all, 8 pixels around
// Edges and curves while an input takes outlines first (InputDef::edgesFirst,
// AF3b P3: the milling outline picks): 24 in all, 12 pixels on each side, so
// a click near an edge on a face takes the edge without hitting it exactly.
constexpr int kOutlineEdgeSensitivity = 20;

// An interactive context whose picks rank an edge or vertex near the
// cursor before the face it bounds (mitcad#29). OCCT sorts what lies under
// the cursor by depth, so near an edge the face beside it often wins: on
// an inside corner the faces rise towards the eye and are always closer
// than the edge. Here, when the nearest item is a body's face, the edges
// and vertices of that face that are within their pick width come first,
// whatever their depth, nearest the cursor first; the same for the
// vertices of a nearest edge. An edge only counts when it lies on the
// face's surface where the face was hit, so the edges a curved face hides
// behind itself (a cylinder's far seam) do not. Before that, a surface
// actually under the cursor comes before another body's surface found only
// within its pick width beside the cursor (a cylinder's outline beside the
// part of a cube's face that shows, mitcad#3583): the surfaces are tried
// again a pixel around the cursor and the nearest there is first. First of
// all, where an input takes a body's faces and the whole body (Unstitch,
// Shell), the body's face under the cursor comes before the whole body
// (mitcad#4102: a surface body's whole-body owner ties with its faces in
// OCCT's order); the whole body is picked where the input refuses that
// face, or by its Browser row. The highlight under the cursor and a click
// take the same first item.
occ::handle<AIS_InteractiveContext> makePickContext(const occ::handle<V3d_Viewer>& viewer);

// Selection overlays share a pick source with their original body in the
// same occurrence. The topology stays local to that source, so its edges
// and vertices can rank before a selected face on another AIS object.
// The answer depends on the owner's object alone: it is asked once for each
// object in a pick (view/PickAnswers.hpp, mitcad#6227).
using PickSourceResolver = std::function<const SelectMgr_SelectableObject*(
    const occ::handle<SelectMgr_EntityOwner>&)>;
void setPickSources(const occ::handle<AIS_InteractiveContext>& context, PickSourceResolver resolve);

// What the last pick ranked (mitcad#5721): the faces, edges, vertices and
// other items found under the cursor, and the objects whose source was asked
// for them, never more than the items.
struct PickCost {
  int hits = 0;
  int objectsAsked = 0;
};
PickCost pickCost(const occ::handle<AIS_InteractiveContext>& context);

// What the picks of a context have worked on besides finding the hits, since
// the start (mitcad#5877): the search trees built and their time (the faces'
// and edges' own, which OCCT builds at the first pick that meets them, and
// those of the lines of sight, setPickOccluders; every view's), and the time
// of the rules above that order the hits. Read before and after a pick.
struct PickWork {
  long long trees = 0;
  long long treesNs = 0;
  long long orderingNs = 0;
};
PickWork pickWork(const occ::handle<AIS_InteractiveContext>& context);

// The search trees ahead of the picks (mitcad#5877), so that the first hover,
// click or search over a dense assembly does not wait for them: gathers the
// faces and edges that can be picked now and have none yet, and builds them
// for about `milliseconds`; true while some are left. What a pick meets
// before its turn is built then, as without this; so is a face or edge of
// more than 20 000 triangles or segments, which would hold up the window.
void queuePickTrees(const occ::handle<AIS_InteractiveContext>& context);
bool buildPickTrees(const occ::handle<AIS_InteractiveContext>& context, int milliseconds);

// Room in the context's and its selector's maps for `more` objects about to
// be displayed (mitcad#6489): the 50 192 entities of a dense drawing,
// displayed one by one, had them grow step by step, each step placing every
// object again. What is displayed and picked is the same without it.
void reserveDisplayed(const occ::handle<AIS_InteractiveContext>& context, std::size_t more);

// The body object a selection overlay covers while a command's preview
// shows that body changed (the same body and occurrence, another shape),
// or null. Where the overlay is hit no farther than that body's first hit
// (within both pick tolerances), its hits come before that body's, so a
// click takes the selected item, or one of its edges, as drawn, not the
// preview's face of the same name under it (mitcad#672). The preview's
// own items still win where they lie in front. Asked once for each object
// in a pick, as the sources are.
using PickCoverResolver = PickSourceResolver;
void setPickCovers(const occ::handle<AIS_InteractiveContext>& context, PickCoverResolver resolve);

// With MITCAD_LOG_PICK_RAY=1 in the environment (a diagnosis, mitcad#3583),
// each click's or hover's surfaces that the narrow test above compares are
// logged ("Pick ray: ..."), named by this function.
using PickNamer = std::function<std::string(const occ::handle<SelectMgr_EntityOwner>&)>;
void setPickNamer(const occ::handle<AIS_InteractiveContext>& context, PickNamer name);

// The active component first (mitcad#420): with a preference set on a
// context makePickContext made, a click's and the hover's items under the
// cursor are ordered with the preferred owners first (each group in the
// order above), so the nearest preferred one is taken before nearer others;
// where none is preferred (or all are), the order stays. The answer depends on
// the owner's object alone, and is asked once for each object in a pick; so
// it is for setPickLast and setPickOccluders. pickPrioritized():
// the last such pick put a preferred owner before a nearer other one.
using PickPreference = std::function<bool(const occ::handle<SelectMgr_EntityOwner>&)>;
void setPickPriority(const occ::handle<AIS_InteractiveContext>& context, PickPreference preferred);
bool pickPrioritized(const occ::handle<AIS_InteractiveContext>& context);

// Owners put behind the others under the cursor, before the orders above
// (mitcad#656: construction planes while a placement input takes picks,
// so that a shaft or a face the origin planes pass through is picked, not
// the plane in front of it); a plane alone under the cursor is still
// picked. An unset predicate puts none last.
void setPickLast(const occ::handle<AIS_InteractiveContext>& context, PickPreference last);

// Owners that give way to others under the cursor (mitcad#869: Measure's
// sketch curves and points to the bodies' faces, edges and vertices),
// ordered right after setPickCovers' rule and before the others above: the
// owners `over` that lie under the cursor behind the first owner that
// `yields` come before it, in their order; the others keep theirs. Where
// none of `over` is under the cursor, a yielding owner is picked as before.
// Unset predicates move nothing.
void setPickYield(const occ::handle<AIS_InteractiveContext>& context, PickPreference yields,
                  PickPreference over);

// Owners that go ahead of the areas in front of them (mitcad#1222: the
// sketch regions on offer while an input takes profiles, also where their
// plane lies inside or behind a body): the owners `ahead` that lie under
// the cursor behind the first owner that is `passed` (a body's face, a
// whole body, a plane) come before it, in their order; the others keep
// theirs. Ordered after the edge and vertex rules above, so that an edge
// they put first keeps its place, and before the active component's
// preference. Where none of `ahead` is under the cursor, the area is
// picked as before. Unset predicates move nothing. pickMovedAhead(): the
// last such pick put an `ahead` owner before a nearer area.
void setPickAhead(const occ::handle<AIS_InteractiveContext>& context, PickPreference ahead,
                  PickPreference passed);
bool pickMovedAhead(const occ::handle<AIS_InteractiveContext>& context);

// Owners that go ahead of every other item of the model under the cursor
// (mitcad#2729: in sketch mode, the edited sketch's curves and points, also
// a curve of the face's outline under a boss's top edge in the top view):
// the owners `first` that lie under the cursor behind the first owner that
// is `passed` (a body's face, edge or vertex, a whole body, a plane, another
// sketch's curve) come before it, in their order; the others keep theirs.
// Ordered after setPickAhead's rule, so that the edge rules above cannot put
// a body's edge back in front, and before the active component's
// preference. Where none of `first` is under the cursor, the others are
// picked as before. Unset predicates move nothing. pickSketchFirst(): the
// last such pick put a `first` owner before a nearer other one. The view
// also puts a sketch's regions before another sketch's through it while
// Extrude's Profiles take picks (mitcad#5378, OcctViewer::setProfilesOfFirst).
void setPickSketchFirst(const occ::handle<AIS_InteractiveContext>& context, PickPreference first,
                        PickPreference passed);
bool pickSketchFirst(const occ::handle<AIS_InteractiveContext>& context);

// The surfaces that hide what lies behind them from a click and the hover
// (mitcad#5209): the owners whose faces the view draws opaque (a body's
// own object in a style that draws faces, not a see-through, ghosted or
// faded one). A body's face, edge or vertex under the cursor that such a
// face of another body found there hides (one on the line of sight
// through its own picked point, nearer the eye) goes behind the first
// surface under the cursor that is in sight; checked first, before the
// orders above. A body's own faces do not hide its parts here. OCCT's depth tolerance alone let it come first: it is the
// entity's pick width in model units, so zoomed out it reached past a thin
// plate to the stiffener behind it. Unset: no owner hides anything.
void setPickOccluders(const occ::handle<AIS_InteractiveContext>& context, PickPreference hides);

// The faces a click and the hover see through (mitcad#7397: the bodies of
// the Translucent style): where the first item under the cursor is a face
// whose owner is seen `through`, the edges and vertices behind it whose
// owners are `parts` (the bodies'), each within its usual pick width, come
// before it, vertices first, each kind nearest the cursor first. Ordered
// after the face's own edges and vertices, which keep their place before
// it; one that a surface of setPickOccluders hides stays behind. Away from
// any edge or vertex the face is picked, and the faces behind it stay
// behind. The answer to `parts` depends on the owner's object alone, and is
// asked once for each object in a pick. Unset predicates move nothing.
void setPickThrough(const occ::handle<AIS_InteractiveContext>& context, PickPreference through,
                    PickPreference parts);

// The transparent bodies' edges and vertices (mitcad#7452): setPickLast puts
// a transparent body behind everything else under the cursor, so that a
// click goes through it; its edges and vertices, which the view draws, come
// back ahead of the faces and whole bodies there, their own and those behind,
// each within its usual pick width. Vertices go before edges, then the one
// nearer the cursor, then (at one place on screen) the one nearer the eye;
// other bodies' edges and vertices are ranked with them. One that a surface
// of setPickOccluders hides stays behind. `transparent`: the bodies this is
// for; `areas`: planes and sketch regions, passed where they lie behind;
// `preferred`: setPickPriority's answer for those edges and vertices, whose
// objects are not preferred themselves. Uses setPickThrough's `parts`, and
// is ordered after its rule. Each answer depends on the owner's object
// alone. An unset `transparent` moves nothing.
void setPickTransparent(const occ::handle<AIS_InteractiveContext>& context, PickPreference transparent,
                        PickPreference areas, PickPreference preferred);

// The design's own geometry before an axis it lies on (mitcad#7716): an
// owner that is `own` (a sketch's curve or point, a body's edge or vertex)
// whose picked point lies on the line of one of the `axes` (the origin's, a
// construction axis) and at the same place on the screen, both within under
// a pixel, comes before that axis, and before the `planes` right in front
// of it (see-through; in the default view the origin's XZ plane stands
// before its Y axis), but not past a face or a region between them. At the
// same place OCCT's order fell to rounding. Past an own line's end, and where the
// line lies in front of or behind the axis, the order stays; so it does for
// a part another body hides (setPickOccluders). Ordered after that rule and
// before the others, so that a rule that puts a face before an own curve
// (setPickYield) still does. The answer to `axes` depends on the owner's
// object alone, and is asked once for each object in a pick. Unset
// predicates move nothing.
void setPickAxes(const occ::handle<AIS_InteractiveContext>& context, PickPreference axes, PickPreference own,
                 PickPreference planes);

} // namespace mitcad
