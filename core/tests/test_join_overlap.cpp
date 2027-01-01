// SPDX-License-Identifier: MIT
// A Join never leaves its tool apart from a body it overlaps, nor out
// (mitcad#8094, GitHub mitcad/Mitcad#2141), through the model and the real
// kernel. Parts (one ctest each):
//   reported: the reporter's commands: a pipe of 3 mm along a spline projected
//     normal to a cylinder's side, half inside the cylinder. With a tangent of
//     the spline's own at its third point the pipe became a body of its own,
//     "touching at most along an edge". The Pipe's own join, and the same by
//     Combine: one body that holds the pipe's half outside the cylinder,
//     without a warning; or a failure in the words of an overlap the kernel
//     missed that changes no body. Without the tangent: one body of the
//     reported volume.
//   wall: a pipe across a wall of 1.6 mm, thickened from a twisted surface
//     sweep, by both joins: as above. The report had the wall alone there
//     with status ok, the pipe gone.
//   guard: the check of a pipe left out (detail::leaves_out), given the wall
//     alone as the union of the wall and the pipe.
//   apart: the check of a join's pieces (detail::checked_join), given the wall
//     and the pipe as two pieces: one body of both comes back.
//   stub: the same check, given the wall with only a stub of the pipe as the
//     one piece (W-589): the body of both comes back, not the stub.
//   kernel: the kernel's own exact union of the cylinder and the pipe, without
//     and with the spline's tangent, is one solid of both. Where it is not,
//     what the union has of their crossing is printed (describe_union).
//   refused: a ball sunk into a block's side, the kernel's face sections left
//     out of every union (MITCAD_TEST_OCCT_REFUSES="join sections"): no fuzzy
//     value joins the two, and the Join and the Combine fail in the words of
//     that and change no body (W-739).

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BOPAlgo_PaveFiller.hxx>
#include <BOPDS_Curve.hxx>
#include <BOPDS_DS.hxx>
#include <BOPDS_Interf.hxx>
#include <BOPDS_PaveBlock.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <IntTools_Curve.hxx>
#include <Message_Alert.hxx>
#include <Message_Gravity.hxx>
#include <Message_Report.hxx>
#include <NCollection_List.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "../../geometry/src/held_solids.hpp"
#include "../../geometry/src/union_groups.hpp"
#include "bundled_test.hpp"
#include "mitcad/geometry/contact.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_join_overlap.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const std::string kApart = "touches the bodies at most along an edge or at a point";
// A failed Join's words: the kernel's for a feature's, Combine's with the
// bodies' names.
const std::vector<std::string> kFeatureWords = {"the join leaves the bodies apart though they overlap",
                                                "the join leaves out a part of the joined shape"};
const std::vector<std::string> kCombineWords = {"could not be joined to"};

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

// Runs a command; returns its JSON result (empty when it threw).
std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

// A command whose features are all to build.
void built(mitcad::Document& document, const std::string& json) {
  const std::string result = run(document, json);
  if (contains(result, R"("error":")")) {
    std::fprintf(stderr, "%s\n  %s\n", json.c_str(), result.c_str());
    ++failures;
  }
}

double body_volume(const mitcad::Document& document, const char* uid) {
  const auto body = document.body_shape(uid);
  return body ? mitcad::geometry::volume(*body) : -1.0;
}

int body_count(const mitcad::Document& document) {
  const std::string bodies(document.query(R"({"query": "bodies"})"));
  int count = 0;
  for (std::size_t at = bodies.find("\"uid\""); at != std::string::npos; at = bodies.find("\"uid\"", at + 1)) {
    ++count;
  }
  return count;
}

// The reporter's commands up to the pipe: the cylinder F1, the plane F2, the
// sketch F3, the projected curve F4.
rust::Box<mitcad::Document> reported_design(bool tangent) {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  built(*document, R"({"cmd": "add_feature", "name": "Wall", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 120, "height": 220, "operation": "new_body"}})");
  built(*document, R"({"cmd": "add_feature", "name": "Plane", "def": {"type": "construction_plane",
      "definition": {"type": "offset", "plane": "xz", "distance": 70}}})");
  built(*document, R"({"cmd": "sketch.create", "plane": "F2", "upright": true, "name": "Line"})");
  built(*document, R"({"cmd": "sketch.spline", "sketch": "F3",
      "points": [[-25, 8], [5, 60], [10, 120], [45, 190]]})");
  if (tangent) {
    built(*document, R"({"cmd": "sketch.set_spline_tangent", "sketch": "F3", "curve": "c1", "point": "p4",
        "tangent": [1.3589, 0.6004]})");
  }
  built(*document, R"({"cmd": "add_feature", "name": "Curve", "def": {"type": "intersection_curve",
      "first": {"sketch": "F3", "curves": ["c1"]},
      "second": {"geometry": [{"body": "F1.b0", "face": "F1:side0"}]}, "normal": true}})");
  return document;
}

// A flat arch 20 mm wide swept 100 mm along x and turned by 40 degrees (F3),
// thickened to 1.6 mm (F4), and a spline projected on the swept surface (F6).
rust::Box<mitcad::Document> wall_design() {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  built(*document, R"({"cmd": "sketch.create", "plane": "xz"})");
  built(*document, R"({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [100, 0]})");
  built(*document, R"({"cmd": "sketch.create", "plane": "yz"})");
  built(*document, R"({"cmd": "sketch.spline", "sketch": "F2", "points": [[-10, 0], [0, -4], [10, 0]]})");
  built(*document, R"({"cmd": "add_feature", "def": {"type": "sweep", "surface": true,
      "curves": {"sketch": "F2", "curves": ["c1"]}, "path": {"sketch": "F1", "curves": ["c1"]},
      "operation": "new_body", "twist_angle": "40 deg"}})");
  built(*document, R"({"cmd": "add_feature", "def": {"type": "thicken", "bodies": ["F3.b0"], "thickness": 1.6,
      "operation": "new_body"}})");
  built(*document, R"({"cmd": "sketch.create", "plane": "xz"})");
  built(*document, R"({"cmd": "sketch.spline", "sketch": "F5", "points": [[20, -5], [45, 3], [75, -2]]})");
  built(*document, R"json({"cmd": "add_feature", "def": {"type": "intersection_curve",
      "first": {"sketch": "F5", "curves": ["c1"]},
      "second": {"geometry": [{"body": "F3.b0", "face": "F3:side(c1)"}]}}})json");
  return document;
}

std::string pipe(const std::string& path, const std::string& operation, const std::string& participants = "[]") {
  return R"({"cmd": "add_feature", "name": "Rib", "def": {"type": "pipe", "path": {"feature": ")" + path +
         R"("}, "section": "circular", "size": 3, "operation": ")" + operation + R"(", "participants": )" +
         participants + "}}";
}

std::string combine(const std::string& target, const std::string& tool) {
  return R"({"cmd": "add_feature", "def": {"type": "combine", "target": ")" + target + R"(", "tools": [")" + tool +
         R"("], "operation": "join", "keep_tools": false}})";
}

// Runs the join `command` into `target`: one body that gains the pipe's half
// outside it, `gone` bodies fewer and nothing warned of; or a failure in one
// of `words` that changes no body.
void check_join(const char* what, mitcad::Document& document, const std::string& command, const char* target,
                double pipe_volume, int gone, const std::vector<std::string>& words) {
  const int bodies = body_count(document);
  const double before = body_volume(document, target);
  const std::string result = run(document, command);
  const double after = body_volume(document, target);
  std::printf("%s: %.4f mm3 before, %.4f after, %d and %d bodies: %s\n", what, before, after, bodies,
              body_count(document), result.c_str());
  CHECK(before > 0.0);
  if (contains(result, R"("error":null)")) {
    CHECK(body_count(document) == bodies - gone);
    CHECK(after - before > 0.3 * pipe_volume && after - before < 0.7 * pipe_volume);
    CHECK(!contains(std::string(document.query(R"({"query": "timeline"})")), kApart));
    const auto body = document.body_shape(target);
    CHECK(body && BRepCheck_Analyzer(body->occt()).IsValid());
    return;
  }
  bool said = false;
  for (const std::string& text : words) {
    said = said || contains(result, text);
  }
  CHECK(said);
  CHECK(body_count(document) == bodies);
  CHECK(std::abs(after - before) <= 1.0e-9 * before);
}

void reported() {
  // Its section's area times the path's length, 204.258 mm, as it is round and
  // the path runs through its centre. (p4 is the spline's third point, at
  // z = 120; with the tangent at the last one the path has 196.473 mm.)
  constexpr double kPipe = 1443.8;
  {
    rust::Box<mitcad::Document> document = reported_design(true);
    CHECK(std::abs(body_volume(*document, "F1.b0") - 2488141.4) < 0.1);
    check_join("the pipe's join", *document, pipe("F4", "join", R"(["F1.b0"])"), "F1.b0", kPipe, 0, kFeatureWords);
  }
  {
    rust::Box<mitcad::Document> document = reported_design(true);
    built(*document, pipe("F4", "new_body"));
    CHECK(std::abs(body_volume(*document, "F5.b0") - kPipe) < 0.1);
    check_join("the combine", *document, combine("F1.b0", "F5.b0"), "F1.b0", kPipe, 1, kCombineWords);
  }
  rust::Box<mitcad::Document> document = reported_design(false);
  built(*document, pipe("F4", "join", R"(["F1.b0"])"));
  std::printf("without the tangent: %.4f mm3\n", body_volume(*document, "F1.b0"));
  CHECK(body_count(*document) == 1);
  CHECK(std::abs(body_volume(*document, "F1.b0") - 2488827.5) < 0.1);
}

void wall() {
  double pipe_volume = 0.0;
  {
    rust::Box<mitcad::Document> document = wall_design();
    built(*document, pipe("F6", "new_body"));
    pipe_volume = body_volume(*document, "F7.b0");
    CHECK(pipe_volume > 300.0);
    check_join("the combine", *document, combine("F4.b0", "F7.b0"), "F4.b0", pipe_volume, 1, kCombineWords);
  }
  rust::Box<mitcad::Document> document = wall_design();
  check_join("the pipe's join", *document, pipe("F6", "join", R"(["F4.b0"])"), "F4.b0", pipe_volume, 0,
             kFeatureWords);
}

// What the joins above no longer show, as the kernel now finds their
// crossings (mitcad#8094's own part): the wall alone, given as the union of the
// wall and the pipe, leaves the pipe out. The two bodies together do not.
void guard() {
  namespace detail = mitcad::geometry::detail;
  rust::Box<mitcad::Document> document = wall_design();
  built(*document, pipe("F6", "new_body"));
  const auto thin = document->body_shape("F4.b0");
  const auto rib = document->body_shape("F7.b0");
  CHECK(thin && rib);
  if (!thin || !rib) {
    return;
  }
  detail::HeldSolids in_wall(thin->occt());
  const auto elsewhere = [&in_wall](const gp_Pnt& point) { return in_wall.holds(point); };
  detail::HeldSolids alone(thin->occt());
  CHECK(detail::leaves_out(rib->occt(), elsewhere, alone, detail::kUnusedReach));
  detail::HeldSolids both(thin->occt());
  both.add(rib->occt());
  CHECK(!detail::leaves_out(rib->occt(), elsewhere, both, detail::kUnusedReach));
}

// The wall (F4.b0) and the pipe across it (F7.b0) of wall_design.
struct WallAndPipe {
  mitcad::geometry::ShapePtr thin;
  mitcad::geometry::ShapePtr rib;
};

WallAndPipe wall_and_pipe() {
  rust::Box<mitcad::Document> document = wall_design();
  built(*document, pipe("F6", "new_body"));
  const auto thin = document->body_shape("F4.b0");
  const auto rib = document->body_shape("F7.b0");
  CHECK(thin && rib);
  return {thin, rib};
}

// Gives the check of a join the pieces as the union of the wall and the pipe:
// it makes the union again, one body of both, and leaves that one as it is.
void check_mended(const char* what, const mitcad::geometry::BooleanResult& pieces, const WallAndPipe& of) {
  namespace geometry = mitcad::geometry;
  try {
    const geometry::BooleanResult joined = geometry::detail::checked_join(pieces, {of.thin.get()}, *of.rib, 0.0);
    CHECK(joined.pieces.size() == 1);
    if (joined.pieces.size() != 1) {
      return;
    }
    const geometry::BooleanPiece& whole = joined.pieces.front();
    CHECK(whole.sources == std::vector<std::size_t>{0});
    const double pipe_volume = geometry::volume(*of.rib);
    const double gained = geometry::volume(*whole.shape) - geometry::volume(*of.thin);
    std::printf("%s: the wall gains %.4f of the pipe's %.4f mm3\n", what, gained, pipe_volume);
    CHECK(gained > 0.3 * pipe_volume && gained < 0.7 * pipe_volume);
    CHECK(BRepCheck_Analyzer(whole.shape->occt()).IsValid());
    const geometry::BooleanResult again = geometry::detail::checked_join(joined, {of.thin.get()}, *of.rib, 0.0);
    CHECK(again.pieces.size() == 1 && again.pieces.front().shape == whole.shape);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the pieces were not joined: %s\n", what, error.what());
    ++failures;
  }
}

// The other half of that check: the wall and the pipe given as the two pieces
// of their join, as a kernel that misses their crossing leaves them.
void apart() {
  const WallAndPipe of = wall_and_pipe();
  if (!of.thin || !of.rib) {
    return;
  }
  mitcad::geometry::BooleanResult pieces;
  pieces.pieces.push_back({of.thin, {0}});
  pieces.pieces.push_back({of.rib, {}});
  pieces.touched = {true};
  check_mended("left apart", pieces, of);
}

// (W-589) The wall with the pipe's first 15 of 55 mm as the join's one piece:
// it holds points of the pipe, so the pipe is not left out, only cut short.
void stub() {
  namespace geometry = mitcad::geometry;
  const WallAndPipe of = wall_and_pipe();
  if (!of.thin || !of.rib) {
    return;
  }
  geometry::BooleanResult pieces;
  try {
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(of.rib->occt());
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(BRepPrimAPI_MakeBox(gp_Pnt(0.0, -50.0, -50.0), 35.0, 100.0, 100.0).Shape());
    BRepAlgoAPI_Common start;
    start.SetArguments(arguments);
    start.SetTools(tools);
    start.SetNonDestructive(true); // (the pipe is joined whole below)
    start.Build();
    CHECK(start.IsDone() && !start.HasErrors());
    pieces = geometry::boolean(geometry::BooleanOp::Join, {of.thin.get()}, geometry::Shape(start.Shape()));
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the stub was not joined: %s\n", error.what());
    ++failures;
    return;
  }
  CHECK(pieces.pieces.size() == 1 && pieces.touched == std::vector<bool>{true});
  if (pieces.pieces.size() != 1) {
    return;
  }
  const double pipe_volume = geometry::volume(*of.rib);
  const double gained = geometry::volume(*pieces.pieces.front().shape) - geometry::volume(*of.thin);
  std::printf("the stub: the wall gains %.4f of the pipe's %.4f mm3\n", gained, pipe_volume);
  CHECK(gained > 0.05 * pipe_volume && gained < 0.25 * pipe_volume);
  geometry::detail::HeldSolids in_wall(of.thin->occt());
  geometry::detail::HeldSolids held(pieces.pieces.front().shape->occt());
  CHECK(!geometry::detail::leaves_out(
      of.rib->occt(), [&in_wall](const gp_Pnt& point) { return in_wall.holds(point); }, held,
      geometry::detail::kUnusedReach));
  check_mended("cut short", pieces, of);
}

int solids_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The kernel's union of two shapes at a fuzzy value: its solids, -1 where it
// fails.
int united_solids(const TopoDS_Shape& a, const TopoDS_Shape& b, double fuzzy) {
  try {
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(a);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(b);
    BRepAlgoAPI_Fuse fuse;
    fuse.SetArguments(arguments);
    fuse.SetTools(tools);
    fuse.SetNonDestructive(true);
    fuse.SetFuzzyValue(fuzzy);
    fuse.Build();
    return fuse.IsDone() && !fuse.HasErrors() ? solids_of(fuse.Shape()) : -1;
  } catch (const Standard_Failure&) {
    return -1;
  }
}

// A failed union as the kernel has it, in few words: a test's log keeps some
// 2000 characters of its end.
// - Each pair of faces with section curves: per curve its tolerance, how far
//   its curve runs from the two surfaces at most, and its edges (tolerance and
//   the heights of their ends). A curve without an edge was not put in.
// - Into how many pieces each face and edge of the pipe went, 0 for none, and
//   the cylinder's side. A side that two curves cross goes into two.
// - The pipe's seam: how far outside the cylinder it runs (inside: negative).
//   One that runs along the side crosses it at next to no angle.
// - The union at growing fuzzy values, and of each half of the pipe alone.
void describe_union(BRepAlgoAPI_Fuse& fuse, const TopoDS_Shape& cylinder, const TopoDS_Shape& pipe) {
  BOPDS_DS* const store = fuse.DSFiller() == nullptr ? nullptr : fuse.DSFiller()->PDS();
  if (store == nullptr) {
    std::fprintf(stderr, "no intersections\n");
    return;
  }
  for (const occ::handle<Message_Alert>& alert : fuse.GetReport()->GetAlerts(Message_Warning)) {
    std::fprintf(stderr, "warning %s\n", alert->DynamicType()->Name());
  }
  for (const BOPDS_InterfFF& pair : store->InterfFF()) {
    if (pair.Curves().Length() == 0) {
      continue;
    }
    const TopoDS_Face one = TopoDS::Face(store->Shape(pair.Index1()));
    const TopoDS_Face other = TopoDS::Face(store->Shape(pair.Index2()));
    std::fprintf(stderr, "faces of types %d and %d%s\n", static_cast<int>(BRepAdaptor_Surface(one).GetType()),
                 static_cast<int>(BRepAdaptor_Surface(other).GetType()), pair.TangentFaces() ? ", tangent" : "");
    for (const BOPDS_Curve& section : pair.Curves()) {
      double first = 0.0, last = 0.0, off = 0.0, at = 0.0;
      gp_Pnt a, b;
      if (section.Curve().HasBounds() && section.Curve().Bounds(first, last, a, b)) {
        constexpr int kSamples = 40;
        for (int k = 0; k <= kSamples; ++k) {
          const double t = first + (last - first) * k / kSamples;
          const gp_Pnt point = section.Curve().Curve()->Value(t);
          for (const TopoDS_Face& face : {one, other}) {
            const GeomAPI_ProjectPointOnSurf nearest(point, BRep_Tool::Surface(face));
            if (nearest.NbPoints() > 0 && nearest.LowerDistance() > off) {
              off = nearest.LowerDistance();
              at = point.Z();
            }
          }
        }
      }
      std::fprintf(stderr, " curve tol %.2g off %.2g at z %.1f:", section.Tolerance(), off, at);
      for (const occ::handle<BOPDS_PaveBlock>& block : section.PaveBlocks()) {
        int index = -1;
        if (!block->HasEdge(index)) {
          std::fprintf(stderr, " no edge;");
          continue;
        }
        const TopoDS_Edge edge = TopoDS::Edge(store->Shape(index));
        const BRepAdaptor_Curve curve(edge);
        std::fprintf(stderr, " tol %.2g z %.3f to %.3f;", BRep_Tool::Tolerance(edge),
                     curve.Value(curve.FirstParameter()).Z(), curve.Value(curve.LastParameter()).Z());
      }
      std::fprintf(stderr, "\n");
    }
  }
  // Spans much shorter than the others: the sweep's frame rippled there.
  for (TopExp_Explorer f(pipe, TopAbs_FACE); f.More(); f.Next()) {
    const occ::handle<Geom_BSplineSurface> side =
        occ::handle<Geom_BSplineSurface>::DownCast(BRep_Tool::Surface(TopoDS::Face(f.Current())));
    if (side.IsNull()) {
      continue;
    }
    double u = 1.0e100, v = 1.0e100;
    for (int k = 1; k < side->NbUKnots(); ++k) {
      u = std::min(u, side->UKnot(k + 1) - side->UKnot(k));
    }
    for (int k = 1; k < side->NbVKnots(); ++k) {
      v = std::min(v, side->VKnot(k + 1) - side->VKnot(k));
    }
    std::fprintf(stderr, "side: %d u knots, shortest span %.2g; %d v knots, %.2g\n", side->NbUKnots(), u,
                 side->NbVKnots(), v);
  }
  std::fprintf(stderr, "pieces: pipe");
  for (TopExp_Explorer f(pipe, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    std::fprintf(stderr, " [face %d", static_cast<int>(fuse.Modified(face).Extent()));
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      std::fprintf(stderr, " %d", static_cast<int>(fuse.Modified(e.Current()).Extent()));
    }
    std::fprintf(stderr, "]");
  }
  const TopExp_Explorer side(cylinder, TopAbs_FACE);
  std::fprintf(stderr, " cylinder %d\n", static_cast<int>(fuse.Modified(side.Current()).Extent()));
  for (TopExp_Explorer f(pipe, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(e.Current());
      if (edge.Orientation() == TopAbs_REVERSED || !BRep_Tool::IsClosed(edge, face)) {
        continue;
      }
      std::fprintf(stderr, "seam outside:");
      const BRepAdaptor_Curve curve(edge);
      for (int k = 0; k <= 8; ++k) {
        const gp_Pnt point =
            curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 8.0);
        std::fprintf(stderr, " %.4f", std::hypot(point.X(), point.Y()) - 60.0);
      }
      std::fprintf(stderr, "\n");
    }
  }
  std::fprintf(stderr, "solids at fuzzy 1e-6 to 1e-2:");
  for (const double fuzzy : {1.0e-6, 1.0e-5, 1.0e-4, 1.0e-3, 1.0e-2}) {
    std::fprintf(stderr, " %d", united_solids(cylinder, pipe, fuzzy));
  }
  for (const double low : {-100.0, 100.0}) {
    BRepAlgoAPI_Common half(pipe, BRepPrimAPI_MakeBox(gp_Pnt(-100.0, -100.0, low), 200.0, 200.0, 200.0).Shape());
    std::fprintf(stderr, ", half from z %g: %d", low,
                 half.IsDone() && !half.HasErrors() ? united_solids(cylinder, half.Shape(), 0.0) : -1);
  }
  std::fprintf(stderr, "\n");
}

void kernel() {
  // (The case that works first: the log keeps its end, the reported one.)
  for (const bool tangent : {false, true}) {
    const char* const what = tangent ? "with the spline's tangent" : "without it";
    rust::Box<mitcad::Document> document = reported_design(tangent);
    built(*document, pipe("F4", "new_body"));
    const auto cylinder = document->body_shape("F1.b0");
    const auto rib = document->body_shape("F5.b0");
    CHECK(cylinder && rib);
    if (!cylinder || !rib) {
      return;
    }
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(cylinder->occt());
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(rib->occt());
    BRepAlgoAPI_Fuse fuse;
    fuse.SetArguments(arguments);
    fuse.SetTools(tools);
    fuse.SetNonDestructive(true);
    fuse.Build();
    const bool done = fuse.IsDone() && !fuse.HasErrors();
    const int solids = done ? solids_of(fuse.Shape()) : 0;
    CHECK(solids == 1);
    std::fprintf(stderr, "the kernel's exact union %s: done %d, %d solids\n", what, done ? 1 : 0, solids);
    if (solids != 1) {
      describe_union(fuse, cylinder->occt(), rib->occt());
    }
  }
}

// (W-739) Bodies that the kernel leaves apart at every fuzzy value: a ball sunk
// 4 mm into a block's side, joined with the kernel's face sections left out
// (MITCAD_TEST_OCCT_REFUSES, test_join_overlap.cmake). No edge of either comes
// near the other, so what is left of the kernel's work is right, and each of
// its unions is the two solids as they were.
void refused() {
  const char* const block = R"({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-12, -40],
      "length": 82, "width": 34, "height": 52, "symmetric": true, "operation": "new_body"}})";
  const auto ball = [](const std::string& operation) {
    return R"({"cmd": "add_feature", "def": {"type": "sphere", "plane": "xy", "center": [0, 0], "diameter": 20,
        "operation": )" +
           operation + "}}";
  };
  constexpr double kBlock = 82.0 * 34.0 * 52.0;
  const auto unchanged = [](const mitcad::Document& document, const char* uid, double volume) {
    const auto body = document.body_shape(uid);
    CHECK(body && solids_of(body->occt()) == 1 && BRepCheck_Analyzer(body->occt()).IsValid());
    CHECK(std::abs(body_volume(document, uid) - volume) <= 1.0e-6 * volume);
  };
  {
    rust::Box<mitcad::Document> document = mitcad::new_document();
    built(*document, block);
    const std::string result = run(*document, ball(R"("join", "participants": ["F1.b0"])"));
    std::printf("the ball's join: %s\n", result.c_str());
    CHECK(contains(result, "the join leaves the bodies apart though they overlap: the geometry kernel did not find where "
                           "their faces cross; move, turn or resize the joined shape a little and try again"));
    CHECK(body_count(*document) == 1);
    unchanged(*document, "F1.b0", kBlock);
  }
  rust::Box<mitcad::Document> document = mitcad::new_document();
  built(*document, block);
  built(*document, ball(R"("new_body")"));
  const double ball_volume = body_volume(*document, "F2.b0");
  CHECK(ball_volume > 4188.0 && ball_volume < 4189.0);
  const std::string result = run(*document, combine("F1.b0", "F2.b0"));
  std::printf("the combine: %s\n", result.c_str());
  CHECK(contains(result, "Body2 could not be joined to Body1: no joined body could be made of them, as can happen where "
                         "their faces nearly lie on each other; move one of them by a small amount"));
  // (Its cause, in the detail: apart, not an error of the kernel's.)
  CHECK(contains(result, "the union leaves the shapes apart though they overlap"));
  CHECK(body_count(*document) == 2);
  unchanged(*document, "F1.b0", kBlock);
  unchanged(*document, "F2.b0", ball_volume);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(join_overlap) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (part == "reported") {
    reported();
  } else if (part == "wall") {
    wall();
  } else if (part == "guard") {
    guard();
  } else if (part == "apart") {
    apart();
  } else if (part == "stub") {
    stub();
  } else if (part == "kernel") {
    kernel();
  } else if (part == "refused") {
    refused();
  } else {
    std::fprintf(stderr, "usage: join_overlap reported|wall|guard|apart|stub|kernel|refused\n");
    return 2;
  }
  return failures == 0 ? 0 : 1;
}
