// SPDX-License-Identifier: MIT
// Operations leave their inputs as they are (T0e): B-rep fingerprints, the
// input check, and the operations that wrote into their inputs' sub-shapes
// in place (the face merge after booleans, sections, shape healing).

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_List.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "../src/history.hpp"
#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/split.hpp"
#include "mitcad/analysis/compare.hpp"
#include "mitcad/analysis/interference.hpp"
#include "mitcad/analysis/section.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// Sketch1's 60 x 40 rectangle (c1..c4) extruded 20 mm by F2.
ShapePtr block() { return extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20); }

// A p-curve on a plane that none of the edge's faces lies on, as OCCT's
// face merge (ShapeUpgrade_UnifySameDomain) gave the edges of the faces it
// merged.
void add_foreign_pcurve(const TopoDS_Edge& edge) {
  const occ::handle<Geom_Plane> plane = new Geom_Plane(gp_Pln(gp_Pnt(0, 0, 100), gp_Dir(0, 0, 1)));
  const occ::handle<Geom2d_Line> line = new Geom2d_Line(gp_Pnt2d(0, 0), gp_Dir2d(1, 0));
  BRep_Builder().UpdateEdge(edge, line, plane, TopLoc_Location(), 1.0e-7);
}

// The side of a cylinder extruded from circle c<curve>.
std::string side_of_circle(const std::string& feature, int curve) {
  return face_name(feature, "side", "c" + std::to_string(curve));
}

BooleanResult run(BooleanOp op, const std::vector<ShapePtr>& targets, const ShapePtr& tool) {
  std::vector<const Shape*> raw;
  for (const ShapePtr& target : targets) {
    raw.push_back(target.get());
  }
  return boolean(op, raw, *tool);
}

ShapePtr joined(const ShapePtr& target, const ShapePtr& tool) {
  const BooleanResult result = run(BooleanOp::Join, {target}, tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.empty() ? nullptr : result.pieces.front().shape;
}

// Runs `op` and checks that it leaves each input as it was.
template <class Op>
void check_kept(const char* what, const std::vector<ShapePtr>& inputs, Op&& op) {
  std::vector<BrepFingerprint> before;
  for (const ShapePtr& input : inputs) {
    before.push_back(fingerprint(input->occt()));
  }
  try {
    op();
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: unexpected error: %s\n", what, error.what());
    ++failures;
  }
  for (std::size_t i = 0; i < inputs.size(); ++i) {
    const BrepFingerprint after = fingerprint(inputs[i]->occt());
    if (!after.same_brep(before[i])) {
      std::fprintf(stderr, "%s changed input %zu: %s\n", what, i,
                   after.changes_since(before[i]).c_str());
      ++failures;
    }
  }
}

bool same_counts(const BrepFingerprint& a, const BrepFingerprint& b) {
  return a.shapes == b.shapes && a.surfaces == b.surfaces && a.curves == b.curves &&
         a.pcurves == b.pcurves && a.continuities == b.continuities && a.meshes == b.meshes;
}

void test_fingerprint() {
  const ShapePtr box = block();
  const BrepFingerprint before = fingerprint(box->occt());
  CHECK(fingerprint(box->occt()) == before);
  // OCCT's prism shares the bottom's face, wire, edges and vertices with
  // the top (moved by a location). Shape stores the curves of edges on
  // planes: the 4 bottom edges on the bottom, the top (at its location)
  // and a side, and the 4 vertical edges on two sides.
  CHECK(before.shapes == 1 + 1 + 5 + 5 + 8 + 4);
  CHECK(before.surfaces == 5);
  CHECK(before.curves == 8);
  CHECK(before.pcurves == 20);
  CHECK(before.meshes == 0);
  CHECK(before.changes_since(before).empty());
  // The same block again: the same counts, other geometry handles.
  const BrepFingerprint other = fingerprint(block()->occt());
  CHECK(same_counts(other, before));
  CHECK(other.geometry != before.geometry);

  add_foreign_pcurve(box->edge(0));
  const BrepFingerprint after = fingerprint(box->occt());
  CHECK(after != before);
  CHECK(after.pcurves == before.pcurves + 1);
  CHECK(after.surfaces == before.surfaces + 1);
  CHECK(after.topology == before.topology);
  CHECK(after.changes_since(before) == "surfaces 5 -> 6, p-curves 20 -> 21, geometry");

  BRep_Builder().UpdateVertex(box->vertex(0), 1.0e-3);
  const BrepFingerprint wider = fingerprint(box->occt());
  CHECK(wider.changes_since(after) == "tolerances");
  CHECK(!wider.same_brep(after));
  // The bookkeeping flags alone are the same B-rep.
  BrepFingerprint flagged = wider;
  flagged.bookkeeping += 1;
  flagged.flagged[0] += 1;
  CHECK(flagged != wider);
  CHECK(flagged.same_brep(wider));
  CHECK(flagged.changes_since(wider) == "flags (free " + std::to_string(wider.flagged[0]) +
                                            " -> " + std::to_string(wider.flagged[0] + 1) + ")");
}

// The copies operations work on hold what their inputs hold: the same
// counts, structure, tolerances and flags (BRepBuilderAPI_Copy stored
// p-curves for edges on planes, and a boolean on such copies left an
// invalid face where the same boolean on the inputs did not).
void test_input_copy() {
  const ShapePtr lower = extrude("F2", {circle(1, 0, 0, 10)}, 0, 20);
  const ShapePtr upper = extrude("F4", {circle(2, 0, 0, 10)}, 20, 40);
  const std::string bottom = face_name("F2", "start", "r{c1}");
  const ShapePtr rounded =
      fillet("F6", *joined(lower, upper), {edge(bottom, side_of_circle("F2", 1))}, 2);
  for (const ShapePtr& shape : {block(), lower, rounded}) {
    const BrepFingerprint original = fingerprint(shape->occt());
    const detail::InputCopy copy(shape->occt());
    const BrepFingerprint copied = fingerprint(copy.shape());
    CHECK(same_counts(copied, original));
    CHECK(copied.topology == original.topology);
    CHECK(copied.tolerances == original.tolerances);
    CHECK(copied.flags == original.flags);
    CHECK(copied.geometry != original.geometry); // its own curves on surfaces
    CHECK(copy.of(shape->face(0)).IsSame(TopExp_Explorer(copy.shape(), TopAbs_FACE).Current()));
    if (!same_counts(copied, original)) {
      std::fprintf(stderr, "the copy: %s\n", copied.changes_since(original).c_str());
    }
  }
  // Copied together, shapes keep the sub-shapes they share.
  const detail::InputCopy both(std::vector<TopoDS_Shape>{lower->occt(), lower->face(0)});
  bool shared = false;
  for (TopExp_Explorer it(both.shape(0), TopAbs_FACE); it.More(); it.Next()) {
    shared = shared || it.Current().IsSame(both.shape(1));
  }
  CHECK(shared);
  CHECK(!both.shape(1).IsSame(lower->face(0)));
}

// A copy given p-curves of its own (detail::own_pcurves) can have them
// moved in place, as shape healing moves a wire on a periodic surface by
// whole periods, without moving its source's: the input check compares
// handles, not the curves' values, and before mitcad#343 a fillet's failed
// try, healed on its copy, left a later fillet's input body with a torus
// whose p-curves lay periods apart (an invalid face).
void test_own_pcurves() {
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 10)}, 0, 20);
  int side = -1;
  for (int i = 0; i < rod->face_count() && side < 0; ++i) {
    if (BRep_Tool::Surface(rod->face(i))->IsUPeriodic()) {
      side = i;
    }
  }
  CHECK(side >= 0);
  if (side < 0) {
    return;
  }
  const auto starts = [](const TopoDS_Face& face) {
    std::vector<gp_Pnt2d> points;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      double f = 0.0, l = 0.0;
      const occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(TopoDS::Edge(e.Current()), face, f, l);
      points.push_back(c.IsNull() ? gp_Pnt2d(1e9, 1e9) : c->Value(f));
    }
    return points;
  };
  const std::vector<gp_Pnt2d> before = starts(rod->face(side));
  const ShapePtr copy = detail::working_copy(*rod);
  detail::own_pcurves(copy->occt());
  const TopoDS_Face copied = copy->face(side);
  for (TopExp_Explorer e(copied, TopAbs_EDGE); e.More(); e.Next()) {
    double f = 0.0, l = 0.0;
    const occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(TopoDS::Edge(e.Current()), copied, f, l);
    if (!c.IsNull()) {
      c->Translate(gp_Vec2d(2.0 * kPi, 0.0));
    }
  }
  const std::vector<gp_Pnt2d> after = starts(rod->face(side));
  const std::vector<gp_Pnt2d> moved = starts(copied);
  CHECK(after.size() == before.size() && moved.size() == before.size());
  for (std::size_t i = 0; i < before.size() && i < after.size() && i < moved.size(); ++i) {
    CHECK(after[i].Distance(before[i]) < 1e-12);
    CHECK(std::abs(moved[i].X() - before[i].X() - 2.0 * kPi) < 1e-9);
  }
}

// (mitcad#4925) A face whose seam's two curves were swapped in place, as
// OCCT's face merge swaps them on a face it then leaves as it was, is no
// longer among the faces a check where changed may skip
// (detail::FaceCurves): before, the check passed it as kept, and a Join on
// a tube left the tube's side not closed on its surface and unmeshed.
void test_rewritten_curves_checked() {
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 10)}, 0, 20);
  const ShapePtr copy = detail::working_copy(*rod);
  detail::own_pcurves(copy->occt());
  const detail::FaceCurves curves(copy->occt());
  ShapeMap unchanged;
  CHECK(curves.add_kept(unchanged) == 0);
  CHECK(unchanged.Extent() == copy->face_count());
  // The side's seam, its curves swapped as the merge swaps them.
  TopoDS_Face side;
  TopoDS_Edge seam;
  for (int i = 0; i < copy->face_count() && seam.IsNull(); ++i) {
    for (TopExp_Explorer e(copy->face(i), TopAbs_EDGE); e.More(); e.Next()) {
      if (BRep_Tool::IsClosed(TopoDS::Edge(e.Current()), copy->face(i))) {
        side = copy->face(i);
        seam = TopoDS::Edge(e.Current());
        break;
      }
    }
  }
  CHECK(!seam.IsNull());
  if (seam.IsNull()) {
    return;
  }
  const TopoDS_Edge forward = TopoDS::Edge(seam.Oriented(TopAbs_FORWARD));
  const TopoDS_Edge reversed = TopoDS::Edge(seam.Oriented(TopAbs_REVERSED));
  // The curves are taken from the surface, not the face: the face's own
  // orientation would swap which of the two its forward edge reads, and
  // the update below would then store them as they were.
  TopLoc_Location location;
  const occ::handle<Geom_Surface>& surface = BRep_Tool::Surface(side, location);
  double f = 0.0, l = 0.0;
  const occ::handle<Geom2d_Curve> first = BRep_Tool::CurveOnSurface(forward, surface, location, f, l);
  const occ::handle<Geom2d_Curve> second = BRep_Tool::CurveOnSurface(reversed, surface, location, f, l);
  CHECK(!first.IsNull() && !second.IsNull() && first != second);
  BRep_Builder().UpdateEdge(forward, second, first, surface, location, BRep_Tool::Tolerance(seam));
  ShapeMap kept;
  CHECK(curves.add_kept(kept) == 1);
  CHECK(!kept.Contains(side));
  CHECK(kept.Extent() == copy->face_count() - 1);
  // The check where changed now looks at the side (and its neighbours);
  // with every face taken as kept it looked at none.
  detail::WhereChanged before;
  (void)detail::is_valid_where_changed(copy->occt(), unchanged, &before);
  CHECK(before.whole == nullptr && before.faces == 0);
  detail::WhereChanged after;
  (void)detail::is_valid_where_changed(copy->occt(), kept, &after);
  CHECK(after.whole == nullptr && after.faces >= 1);
}

// A body made by OCCT, each face named `feature`:import(i).
ShapePtr imported(const TopoDS_Shape& shape, const std::string& feature) {
  std::vector<Shape::NamedFace> names;
  int i = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {feature + ":import(" + std::to_string(i++) + ")"}});
  }
  return std::make_shared<Shape>(shape, names);
}

// A ring of radii `inner` and `outer` about the line x = 0, z = 36, from
// y = side * from to the axis (y = 0).
TopoDS_Shape ring_along_y(double side, double from, double outer, double inner) {
  const gp_Ax2 axes(gp_Pnt(0, side * from, 36), gp_Dir(0, -side, 0), gp_Dir(1, 0, 0));
  return BRepAlgoAPI_Cut(BRepPrimAPI_MakeCylinder(axes, outer, from).Shape(),
                         BRepPrimAPI_MakeCylinder(axes, inner, from).Shape())
      .Shape();
}

// OCCT's join of `tool` onto a copy of `target`, as the boolean runs it
// (non-destructive, the face merge after it): whether its result is valid,
// and in `rewritten` the copy's faces left in it whose edges' curves on
// them the merge wrote anew in place (detail::FaceCurves).
bool merged_join(const Shape& target, const Shape& tool, int& rewritten) {
  const detail::InputCopy copy(std::vector<TopoDS_Shape>{target.occt(), tool.occt()});
  const detail::FaceCurves before(copy.shape(0));
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(copy.shape(0));
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(copy.shape(1));
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.Build();
  rewritten = -1;
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return false;
  }
  fuse.SimplifyResult();
  ShapeMap unchanged;
  (void)before.add_kept(unchanged);
  ShapeMap own;
  TopExp::MapShapes(copy.shape(0), TopAbs_FACE, own);
  rewritten = 0;
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    if (own.Contains(it.Current()) && !unchanged.Contains(it.Current())) {
      ++rewritten;
    }
  }
  return BRepCheck_Analyzer(fuse.Shape()).IsValid();
}

// The volume of OCCT's plain join of `tool` onto `target`, without the
// merge, run on copies: a plain join raises its arguments' tolerances in
// place, which the check mode reports as a change outside an operation.
double unmerged_volume(const Shape& target, const Shape& tool) {
  const detail::InputCopy copy(std::vector<TopoDS_Shape>{target.occt(), tool.occt()});
  return volume(Shape(BRepAlgoAPI_Fuse(copy.shape(0), copy.shape(1)).Shape()));
}

// Every face of `shape` gets a triangulation (a copy meshed at sizes like
// the 3D view's).
bool every_face_meshed(const TopoDS_Shape& shape) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, true, false).Shape();
  const BRepMesh_IncrementalMesh mesher(copy, 0.05, false, 0.2, false);
  for (TopExp_Explorer it(copy, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    if (BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location).IsNull()) {
      return false;
    }
  }
  return true;
}

// (mitcad#5052) As test_rewritten_curves_checked, through the real merge:
// a pillar of radius 25 from z = 24 to 65 whose side's seam a flange's
// footprint reaches (MitCad Cloud report #1927, mitcad#4925: a flange ring
// of radii 20 and 25 about the point 36 up, the two cylinders of one
// radius crossing in two ellipses that meet at the seam, the flange
// reaching below the pillar's foot), joined, and then a pipe of radii 10
// and 14 in the flange's bore, joined. The join splits the pillar's side
// into two faces meeting at the seam's vertex; OCCT's merge after the join
// swapped the seam's curves trying to join them, gave them up and left
// them so, the side no longer closed on its surface; the boolean found
// that (mitcad#4925) and made the join again without the merge. With port
// patch 5052 the merge puts the curves back: the merged results are valid
// with no face left with its curves rewritten, and the boolean's joins
// are valid bodies of both volumes, every face meshed, their inputs as
// they were. The seam at +x with the flange coming from +y, and at -x with
// it coming from -y (the orientations in which the merge gives the faces
// up).
void test_merge_gives_up_seam_faces_as_they_were() {
  for (const auto& [seam, side] : {std::pair<double, double>{0.0, 1.0}, std::pair<double, double>{180.0, -1.0}}) {
    std::printf("the seam at %g, the flange from %s\n", seam, side > 0 ? "+y" : "-y");
    const double a = seam * kPi / 180.0;
    const ShapePtr pillar = imported(
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 24), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0)), 25,
                                 41)
            .Shape(),
        "F1");
    const ShapePtr flange = imported(ring_along_y(side, 36, 25, 20), "F2");
    int rewritten = -1;
    CHECK(merged_join(*pillar, *flange, rewritten));
    CHECK(rewritten == 0);
    ShapePtr flanged;
    check_kept("the flange's join", {pillar, flange}, [&] { flanged = joined(pillar, flange); });
    CHECK(flanged != nullptr);
    if (!flanged) {
      continue;
    }
    CHECK(BRepCheck_Analyzer(flanged->occt()).IsValid());
    CHECK(every_face_meshed(flanged->occt()));
    const double unmerged = unmerged_volume(*pillar, *flange);
    CHECK_NEAR_TOL(volume(*flanged), unmerged, 1e-6);

    const ShapePtr pipe = imported(ring_along_y(side, 28, 14, 10), "F3");
    rewritten = -1;
    CHECK(merged_join(*flanged, *pipe, rewritten));
    CHECK(rewritten == 0);
    ShapePtr piped;
    check_kept("the pipe's join", {flanged, pipe}, [&] { piped = joined(flanged, pipe); });
    CHECK(piped != nullptr);
    if (!piped) {
      continue;
    }
    CHECK(BRepCheck_Analyzer(piped->occt()).IsValid());
    CHECK(every_face_meshed(piped->occt()));
    const double unmerged_piped = unmerged_volume(*flanged, *pipe);
    CHECK_NEAR_TOL(volume(*piped), unmerged_piped, 1e-6);
  }
}

// The check mode: test_main turns it on for the whole run and wants no
// change reported at the end, so this runs first and clears what it made.
void test_input_check_reports() {
  CHECK(input_checks_enabled());
  clear_input_changes();
  const ShapePtr box = block();
  {
    const CheckedOperation operation("test change");
    const TopoDS_Edge& edge = box->edge(0);
    add_foreign_pcurve(edge);
  }
  std::vector<std::string> changes = input_changes();
  CHECK(changes.size() == 1);
  if (!changes.empty()) {
    CHECK(changes[0].find("test change changed an input, a shape of 6 faces (F2:") == 0);
    CHECK(changes[0].find(": surfaces 5 -> 6, p-curves 20 -> 21, geometry") != std::string::npos);
  }
  // Read outside an operation and changed there: the next operation tells.
  clear_input_changes();
  add_foreign_pcurve(box->edge(1));
  { const CheckedOperation operation("test read"); }
  changes = input_changes();
  CHECK(changes.size() == 1);
  if (!changes.empty()) {
    CHECK(changes[0].find("changed outside checked operations (after test change, before test "
                          "read): surfaces") != std::string::npos);
  }
  // Nothing changed: nothing reported.
  clear_input_changes();
  {
    const CheckedOperation operation("test nothing");
    CHECK(box->occt().ShapeType() == TopAbs_SOLID);
  }
  CHECK(input_changes().empty());
  clear_input_changes();
}

// ShapeUpgrade_UnifySameDomain, which merges the coplanar faces a boolean
// leaves (SimplifyResult), gives the edges of the faces it merges p-curves
// on the merged face's surface in place, also in OCCT's safe input mode:
// those edges were the cached inputs' own.
void test_joins_leave_inputs() {
  const ShapePtr base = block();
  // Flush with the block's top, bottom and back: faces to merge.
  const ShapePtr extension = extrude("F4", {rectangle(5, 60, 0, 20, 40)}, 0, 20);
  check_kept("a join merging faces", {base, extension},
             [&] { CHECK(joined(base, extension)->face_count() == 6); });
  const ShapePtr boss = extrude("F6", {rectangle(9, 10, 10, 20, 10)}, 0, 30);
  check_kept("a join", {base, boss}, [&] { joined(base, boss); });
  // A cut flush with the block's front leaves a step whose faces merge.
  const ShapePtr slot = extrude("F8", {rectangle(13, 0, 0, 60, 10)}, 10, 30);
  check_kept("a cut", {base, slot}, [&] { run(BooleanOp::Cut, {base}, slot); });
  check_kept("an intersection", {base, boss}, [&] { run(BooleanOp::Intersect, {base}, boss); });
  const ShapePtr second = extrude("F10", {rectangle(17, 80, 0, 20, 40)}, 0, 20);
  check_kept("a union", {base, extension, second}, [&] {
    unite({base.get(), extension.get(), second.get()});
  });
  // Two cylinders one on the other: their sides merge into one face, on
  // the lower one's surface, whose p-curves the upper one's edges need.
  const ShapePtr lower = extrude("F12", {circle(21, 0, 0, 10)}, 0, 20);
  const ShapePtr upper = extrude("F14", {circle(22, 0, 0, 10)}, 20, 40);
  check_kept("a join merging cylinders", {lower, upper},
             [&] { CHECK(joined(lower, upper)->face_count() == 3); });
  // The same with a step: the sides of a wider ring flush with a cylinder.
  const ShapePtr ring = extrude("F16", {circle(23, 0, 0, 10)}, 40, 45);
  check_kept("a join of three cylinders", {lower, upper, ring}, [&] {
    const ShapePtr two = joined(lower, upper);
    joined(two, ring);
  });
}

// BRepAlgoAPI_Section in its default (destructive) mode may give the
// sections' faces p-curves and tolerances in place.
void test_sections_leave_inputs() {
  const ShapePtr base = block();
  const Tool at20 = Tool::of_plane(gp_Pln(gp_Pnt(20, 0, 0), gp_Dir(1, 0, 0)));
  check_kept("a split of faces", {base}, [&] { split_faces("F7", *base, {end_cap("F2", 1)}, at20); });
  check_kept("a split of the body", {base}, [&] { split_body("F7", *base, at20); });
  // A setback corner cuts the roundings across with sections.
  FilletSet three;
  three.edges = {edge(side("F2", 1, 0), side("F2", 1, 1)),
                 edge(end_cap("F2", 1), side("F2", 1, 0)),
                 edge(end_cap("F2", 1), side("F2", 1, 1))};
  three.radius = 2;
  check_kept("a setback corner", {base}, [&] { fillet("F5", *base, {three}, false); });
}

// The analysis library's booleans ran destructive: comparing a body with
// another nearly the same (the .f3d import's final comparison with the stored
// bodies) gave its edges p-curves on the other's surfaces.
void test_analyses_leave_inputs() {
  const ShapePtr base = block();
  // Nearly the base: a block 0.01 mm longer, made apart.
  const ShapePtr longer = extrude("F4", {rectangle(5, 0, 0, 60.01, 40)}, 0, 20);
  const ShapePtr boss = extrude("F6", {rectangle(9, 10, 10, 20, 10)}, 0, 30);
  check_kept("a comparison", {base, longer}, [&] {
    mitcad::analysis::CompareOptions options;
    options.samples = 200;
    mitcad::analysis::compare(base->occt(), longer->occt(), options);
  });
  check_kept("interference", {base, boss},
             [&] { mitcad::analysis::interferences({base->occt(), boss->occt()}); });
  check_kept("a section", {base}, [&] {
    mitcad::analysis::section(base->occt(), mitcad::analysis::Plane{{0, 0, 10}, {0, 0, 1}});
  });
  check_kept("a clip", {base}, [&] {
    mitcad::analysis::clip(base->occt(), mitcad::analysis::Plane{{0, 0, 10}, {0, 0, 1}});
  });
  // The clip's other attempts too (mitcad#1230): the cut with a fuzzy value
  // and the cut at the plane moved along its normal.
  check_kept("a fuzzy clip", {base}, [&] {
    mitcad::analysis::clip_by(base->occt(), mitcad::analysis::Plane{{0, 0, 10}, {0, 0, 1}},
                              mitcad::analysis::ClipAttempt::Fuzzy);
  });
  check_kept("a clip at the moved plane", {base}, [&] {
    mitcad::analysis::clip_by(base->occt(), mitcad::analysis::Plane{{0, 0, 10}, {0, 0, 1}},
                              mitcad::analysis::ClipAttempt::Moved);
  });
}

// OCCT's offsets and lofts widened the tolerances of their input's edges.
void test_offsets_and_lofts_leave_inputs() {
  const ShapePtr base = block();
  ShellSpec spec;
  spec.inside = 2;
  spec.faces = {end_cap("F2", 1)};
  check_kept("a shell", {base}, [&] { shell("F5", *base, spec); });
  spec.faces.clear();
  spec.outside = 1;
  check_kept("a closed shell", {base}, [&] { shell("F5", *base, spec); });
  // A loft from the block's top to a smaller square above it.
  LoftSpec loft_spec;
  loft_spec.feature = "F5";
  LoftSection top;
  top.kind = LoftSection::Kind::Face;
  top.body = base;
  top.face = end_cap("F2", 1);
  LoftSection square;
  square.kind = LoftSection::Kind::Region;
  square.frame.origin = gp_Pnt(0, 0, 40);
  square.region = rectangle(21, 10, 10, 40, 20);
  loft_spec.sections = {top, square};
  check_kept("a loft from a face", {base}, [&] { loft(loft_spec); });
  // A loft tangent to the walls of a ring from its top, a face with a hole
  // (mitcad#1183): the ring and its face's hole stay as they were.
  Region holed = circle(31, 0, 0, 10);
  holed.loops.push_back(circle(32, 0, 0, 5).loops.front());
  const ShapePtr ring = extrude("F7", {holed}, 0, 20);
  LoftSpec from_ring;
  from_ring.feature = "F9";
  LoftSection ring_top;
  ring_top.kind = LoftSection::Kind::Face;
  ring_top.body = ring;
  ring_top.face = "F7:end(r{c31})";
  LoftSection disc;
  disc.kind = LoftSection::Kind::Region;
  disc.frame.origin = gp_Pnt(0, 0, 40);
  disc.region = circle(33, 0, 0, 5);
  from_ring.sections = {ring_top, disc};
  from_ring.start.kind = LoftEnd::Kind::Tangent;
  check_kept("a tangent loft from a face with a hole", {ring}, [&] { loft(from_ring); });
}

// Imported bodies can have edge tolerances larger than their vertices'.
// Moving one face must not let OCCT propagate new
// tolerances or p-curves into the other, cached faces (mitcad#618).
void test_face_offsets_leave_tolerant_inputs() {
  const ShapePtr base = block();
  const detail::InputCopy copy(base->occt());
  const TopoDS_Shape converted = copy.shape();
  BRep_Builder builder;
  for (TopExp_Explorer it(converted, TopAbs_EDGE); it.More(); it.Next()) {
    builder.UpdateEdge(TopoDS::Edge(it.Current()), 1e-3);
  }
  std::vector<Shape::NamedFace> named;
  for (int i = 0; i < base->face_count(); ++i) {
    named.push_back({copy.of(base->face(i)), base->face_names(i)});
  }
  const ShapePtr tolerant = std::make_shared<Shape>(converted, named);
  const std::string top = end_cap("F2", 1);
  const std::string front = side("F2", 1, 0);
  check_kept("an offset face on a tolerant body", {tolerant}, [&] {
    const ShapePtr taller = offset_faces("F7", *tolerant, {top}, 5);
    CHECK_NEAR(volume(*taller), 60.0 * 40 * 25);
    CHECK(faces_named(*taller, top) == 1);
    CHECK(faces_named(*taller, front) == 1);
  });
  check_kept("a replaced face on a tolerant body", {tolerant}, [&] {
    const ShapePtr taller = replace_faces(
        "F7", *tolerant, {top}, Tool::of_plane(gp_Pln(gp_Pnt(0, 0, 25), gp_Dir(0, 0, 1))));
    CHECK_NEAR(volume(*taller), 60.0 * 40 * 25);
    CHECK(faces_named(*taller, "F7:replace(" + top + ")") == 1);
    CHECK(faces_named(*taller, front) == 1);
  });
}

// The offset of a periodic B-spline can fail after OCCT has worked on its
// input. A refused operation must leave cached geometry intact as well.
void test_failed_face_offsets_leave_spline_inputs() {
  const ShapePtr pin = extrude("F2", {circle(5, 0, 0, 10)}, 0, 20);
  BRepBuilderAPI_NurbsConvert nurbs(pin->occt(), true);
  const TopoDS_Shape converted = nurbs.Shape();
  BRep_Builder builder;
  for (TopExp_Explorer it(converted, TopAbs_EDGE); it.More(); it.Next()) {
    builder.UpdateEdge(TopoDS::Edge(it.Current()), 1e-3);
  }
  std::vector<Shape::NamedFace> named;
  for (int i = 0; i < pin->face_count(); ++i) {
    named.push_back({nurbs.ModifiedShape(pin->face(i)), pin->face_names(i)});
  }
  const ShapePtr spline = std::make_shared<Shape>(converted, named);
  check_kept("a failed offset face on a tolerant spline body", {spline}, [&] {
    CHECK(throws_with([&] { offset_faces("F7", *spline, {"F2:end(r{c5})"}, 5); },
                      "the neighbouring faces cannot follow the moved faces"));
  });
}

void test_dressups_leave_inputs() {
  const ShapePtr base = block();
  const std::string corner = edge(side("F2", 1, 0), side("F2", 1, 1));
  check_kept("a fillet", {base}, [&] { fillet("F5", *base, {corner}, 3); });
  ChamferSpec spec;
  spec.distance = 2;
  check_kept("a chamfer", {base}, [&] { chamfer("F5", *base, {corner}, spec); });
  ChamferSet two;
  two.edges = {corner, edge(end_cap("F2", 1), side("F2", 1, 0))};
  two.spec = spec;
  check_kept("a blend chamfer corner", {base},
             [&] { chamfer("F5", *base, {two}, ChamferCorner::Blend); });
}

// The same join computed again after other operations ran on its inputs
// (as an import tries several definitions before the one it keeps) gives
// the same B-rep: before T0e, the face merges of the joins tried first left
// p-curves and surfaces on the block's edges, which the second join then
// carried, and on a corpus design the merge of that second join broke
// (BRepCheck_UnorientableShape) where a fresh one did not.
void test_join_same_after_other_operations() {
  const ShapePtr base = block();
  const ShapePtr extension = extrude("F4", {rectangle(5, 60, 0, 20, 40)}, 0, 20);
  const BrepFingerprint fresh = fingerprint(joined(base, extension)->occt());
  // Tries on the same block: joins flush with its other sides, a cut.
  joined(base, extrude("F6", {rectangle(9, -20, 0, 20, 40)}, 0, 20));
  joined(base, extrude("F8", {rectangle(13, 0, 40, 60, 20)}, 0, 20));
  joined(base, extrude("F10", {rectangle(17, 0, -10, 60, 10)}, 0, 20));
  run(BooleanOp::Cut, {base}, extrude("F12", {rectangle(21, 0, 0, 60, 10)}, 10, 30));
  const BrepFingerprint again = fingerprint(joined(base, extension)->occt());
  CHECK(same_counts(again, fresh));
  if (!same_counts(again, fresh)) {
    std::fprintf(stderr, "the join again: %s\n", again.changes_since(fresh).c_str());
  }

  // The same on curved faces: a cylinder joined with one on top of it,
  // after joins with others above and below it that merge their sides.
  const ShapePtr rod = extrude("F14", {circle(25, 0, 0, 10)}, 0, 20);
  const ShapePtr top = extrude("F16", {circle(26, 0, 0, 10)}, 20, 30);
  const BrepFingerprint fresh_rod = fingerprint(joined(rod, top)->occt());
  joined(rod, extrude("F18", {circle(27, 0, 0, 10)}, -10, 0));
  joined(rod, extrude("F20", {circle(28, 0, 0, 10)}, 20, 25));
  split_faces("F22", *rod, {side_of_circle("F14", 25)},
              Tool::of_plane(gp_Pln(gp_Pnt(0, 0, 10), gp_Dir(0, 0, 1))));
  const BrepFingerprint again_rod = fingerprint(joined(rod, top)->occt());
  CHECK(same_counts(again_rod, fresh_rod));
  if (!same_counts(again_rod, fresh_rod)) {
    std::fprintf(stderr, "the cylinders' join again: %s\n",
                 again_rod.changes_since(fresh_rod).c_str());
  }
}

} // namespace

void input_check_self_tests() {
  guarded("test_fingerprint", test_fingerprint);
  guarded("test_input_check_reports", test_input_check_reports);
}

void input_check_tests() {
  guarded("test_input_copy", test_input_copy);
  guarded("test_own_pcurves", test_own_pcurves);
  guarded("test_joins_leave_inputs", test_joins_leave_inputs);
  guarded("test_sections_leave_inputs", test_sections_leave_inputs);
  guarded("test_dressups_leave_inputs", test_dressups_leave_inputs);
  guarded("test_analyses_leave_inputs", test_analyses_leave_inputs);
  guarded("test_offsets_and_lofts_leave_inputs", test_offsets_and_lofts_leave_inputs);
  guarded("test_face_offsets_leave_tolerant_inputs", test_face_offsets_leave_tolerant_inputs);
  guarded("test_failed_face_offsets_leave_spline_inputs", test_failed_face_offsets_leave_spline_inputs);
  guarded("test_join_same_after_other_operations", test_join_same_after_other_operations);
  // Faces whose edges' curves a merge rewrote in place are checked (mitcad#4925).
  guarded("test_rewritten_curves_checked", test_rewritten_curves_checked);
  // A group of faces the merge gives up keeps its edges' curves (port
  // patch 5052, mitcad#5052).
  guarded("test_merge_gives_up_seam_faces_as_they_were", test_merge_gives_up_seam_faces_as_they_were);
}

} // namespace test
