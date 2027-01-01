// SPDX-License-Identifier: MIT
// Combine Join of two half-round pipe rails and twelve pipe ribs (mitcad#8088,
// MitCad Cloud report 2779), built as the reported design builds them, on
// generated geometry. Two pipes of diameter 0.15 (F4, F5) follow the two half
// circles that bound a surface turned half a turn about Z. A pipe of diameter
// 0.10 (F6) runs from a point of the one path to the point of the other beside
// it, and a circular pattern (F7) repeats it to twelve over -180 degrees, so
// that the first and the last stand at the rails' ends: half of each reaches
// past the rail's flat end. In the reported design the ribs are quarter
// circles: along the axis at the inner rail, straight out at the outer one
// (radii 0.35 and 2.65, 2.3 apart along the axis). Combine1 joins F4's body with
// the ribs, the last copy first and F6's body last; Combine2 joins F5's body
// with that one.
//
// After each union: one valid closed solid, material along every rib, on its
// axis and near its wall on four sides, from the one path to the other, every
// face covered by the view's mesh, and no face inside the solid.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <iterator>
#include <optional>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <Poly_Triangulation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/held_solids.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/transform.hpp"
#include "mitcad/io/mesh.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kRail = 0.075; // the rails' radius
constexpr double kRib = 0.05;   // the ribs' radius
constexpr int kRibs = 12;

// The two paths' radii and heights. `arched`: the ribs are quarters of an
// ellipse (of a circle where the radii and the heights differ by as much) that
// leave the first rail along the axis and reach the second straight out;
// `from_second`: their path is drawn from the second rail to the first.
// `turned`: the rails' paths begin where the first rib stands.
struct Layout {
  const char* name;
  double radius1;
  double height1;
  double radius2;
  double height2;
  bool arched = false;
  bool from_second = false;
  bool turned = false;
};

g::ShapePtr rail(const char* feature, double radius, double height, bool turned = false) {
  g::PathCurve arc;
  arc.name = "c1";
  arc.curve.kind = g::ModelCurveKind::Conic;
  arc.curve.center = gp_Pnt(0.0, 0.0, height);
  arc.curve.normal = gp_Dir(0.0, 0.0, turned ? -1.0 : 1.0);
  arc.curve.x_axis = gp_Dir(turned ? -1.0 : 1.0, 0.0, 0.0);
  arc.curve.major = radius;
  arc.curve.minor = radius;
  arc.curve.first = 0.0;
  arc.curve.last = kPi;
  g::PipeSpec spec;
  spec.feature = feature;
  spec.path = {arc};
  spec.size = 2.0 * kRail;
  return g::pipe(spec);
}

// The angle of the rib `k` of the pattern: F6's own at half a turn.
double angle_of(int k) { return kPi - kPi * k / (kRibs - 1); }

gp_Pnt at(double radius, double height, double angle) {
  return gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), height);
}

// The point of the rib's axis at the share `s` of the way from the first rail's
// path to the second's, and the direction there.
gp_Pnt on_axis(const Layout& layout, double angle, double s) {
  if (!layout.arched) {
    return at(layout.radius1 + s * (layout.radius2 - layout.radius1),
              layout.height1 + s * (layout.height2 - layout.height1), angle);
  }
  return at(layout.radius2 + (layout.radius1 - layout.radius2) * std::cos(0.5 * kPi * s),
            layout.height1 + (layout.height2 - layout.height1) * std::sin(0.5 * kPi * s), angle);
}

gp_Vec along_axis(const Layout& layout, double angle, double s) {
  return gp_Vec(on_axis(layout, angle, s - 1.0e-4), on_axis(layout, angle, s + 1.0e-4)).Normalized();
}

// The path of F6, Sketch2's c4.
g::PathCurve rib_path(const Layout& layout) {
  g::PathCurve path;
  path.name = "c4";
  const gp_Pnt first = at(layout.radius1, layout.height1, kPi);
  const gp_Pnt second = at(layout.radius2, layout.height2, kPi);
  const gp_Pnt start = layout.from_second ? second : first;
  const gp_Pnt end = layout.from_second ? first : second;
  if (!layout.arched) {
    path.curve.kind = g::ModelCurveKind::Line;
    path.curve.start = start;
    path.curve.end = end;
    return path;
  }
  const gp_Pnt center = at(layout.radius2, layout.height1, kPi);
  const gp_Dir to_start(gp_Vec(center, start));
  const gp_Dir to_end(gp_Vec(center, end));
  path.curve.kind = g::ModelCurveKind::Conic;
  path.curve.center = center;
  path.curve.normal = to_start.Crossed(to_end);
  path.curve.x_axis = to_start;
  path.curve.major = center.Distance(start);
  path.curve.minor = center.Distance(end);
  path.curve.first = 0.0;
  path.curve.last = 0.5 * kPi;
  return path;
}

// F6's rib and its copies F7.b0 to F7.b10.
std::vector<g::ShapePtr> ribs(const Layout& layout) {
  g::PipeSpec spec;
  spec.feature = "F6";
  spec.path = {rib_path(layout)};
  spec.size = 2.0 * kRib;
  std::vector<g::ShapePtr> made = {g::pipe(spec)};
  for (int k = 1; k < kRibs; ++k) {
    const double turn = -kPi * k / (kRibs - 1);
    g::Affine map;
    map.linear = {{{std::cos(turn), -std::sin(turn), 0.0}, {std::sin(turn), std::cos(turn), 0.0}, {0.0, 0.0, 1.0}}};
    made.push_back(g::transform_shape(*made.front(), map, "F7:inst" + std::to_string(k + 1)));
  }
  return made;
}

int solid_count(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// How many edges that are not degenerate bound other than two faces, or one
// twice; -1 for a shape without edges.
int not_closed(const TopoDS_Shape& shape) {
  g::ShapeMap edges;
  std::vector<int> uses;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    if (BRep_Tool::Degenerated(TopoDS::Edge(it.Current()))) {
      continue;
    }
    const auto index = static_cast<std::size_t>(edges.Add(it.Current()));
    uses.resize(static_cast<std::size_t>(edges.Extent()), 0);
    ++uses[index - 1];
  }
  const auto count = std::count_if(uses.begin(), uses.end(), [](int n) { return n != 2; });
  return uses.empty() ? -1 : static_cast<int>(count);
}

// The view's final tier (app/view/ViewTessellation.hpp, viewMeshOptions).
mitcad::io::MeshOptions view_options() {
  mitcad::io::MeshOptions options{0.01, 12.0 * kPi / 180.0, false, 20000, true, true};
  options.size_deviation = 1.0e-3;
  options.size_deviation_max = 0.5;
  options.interior_angle = 15.0 * kPi / 180.0;
  options.hold_face_triangles = true;
  options.small_circle_segments = 12;
  return options;
}

// The faces the view's mesh leaves out or covers by less than nine tenths or
// more than eleven tenths of their area.
int uncovered(const char* what, const TopoDS_Shape& shape) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, true, false).Shape();
  mitcad::io::mesh_all_in_place({copy}, view_options());
  int bad = 0;
  int index = 0;
  for (TopExp_Explorer it(copy, TopAbs_FACE); it.More(); it.Next(), ++index) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(face, location);
    double covered = 0.0;
    for (int k = 1; !mesh.IsNull() && k <= mesh->NbTriangles(); ++k) {
      int a = 0, b = 0, c = 0;
      mesh->Triangle(k).Get(a, b, c);
      covered += 0.5 * gp_Vec(mesh->Node(a), mesh->Node(b)).CrossMagnitude(gp_Vec(mesh->Node(a), mesh->Node(c)));
    }
    GProp_GProps properties;
    BRepGProp::SurfaceProperties(face, properties);
    const double area = std::abs(properties.Mass());
    if (covered < 0.9 * area || covered > 1.1 * area) {
      const gp_Pnt centre = properties.CentreOfMass();
      std::fprintf(stderr, "%s: face %d (kind %d) at (%.3f, %.3f, %.3f): %.6f mm2, its mesh %.6f\n", what, index,
                   static_cast<int>(BRepAdaptor_Surface(face, false).GetType()), centre.X(), centre.Y(), centre.Z(),
                   area, covered);
      ++bad;
    }
  }
  return bad;
}

// The ribs of which a point has no material, `points` along each.
int broken_ribs(const char* what, const Layout& layout, const TopoDS_Shape& shape) {
  constexpr int kPoints = 24;
  BRepClass3d_SolidClassifier classifier(shape);
  int broken = 0;
  for (int k = 0; k < kRibs; ++k) {
    const double angle = angle_of(k);
    const gp_Vec across(-std::sin(angle), std::cos(angle), 0.0); // along the rails
    int out = 0;
    for (int i = 0; i <= kPoints; ++i) {
      const double s = (i + 0.25) / (kPoints + 0.5);
      const gp_Pnt axis = on_axis(layout, angle, s);
      const gp_Vec other = along_axis(layout, angle, s).Crossed(across).Normalized();
      for (const gp_Vec& aside : {gp_Vec(), across, across.Reversed(), other, other.Reversed()}) {
        classifier.Perform(axis.Translated(aside * (0.9 * kRib)), 1.0e-7);
        out += classifier.State() == TopAbs_IN ? 0 : 1;
      }
    }
    if (out > 0) {
      std::fprintf(stderr, "%s: rib %d of %d: %d of %d points have no material\n", what, k + 1, kRibs, out,
                   5 * (kPoints + 1));
      ++broken;
    }
  }
  return broken;
}

void check_union(const std::string& what, const Layout& layout, const g::Shape& made,
                 const std::vector<TopoDS_Shape>& joined) {
  const TopoDS_Shape& shape = made.occt();
  const int solids = solid_count(shape);
  const bool valid = BRepCheck_Analyzer(shape).IsValid();
  const int open = not_closed(shape);
  const bool inner = g::detail::has_inner_faces(shape, joined);
  const int broken = broken_ribs(what.c_str(), layout, shape);
  const int bare = uncovered(what.c_str(), shape);
  char line[400];
  std::snprintf(line, sizeof line,
                "%s: %d solids, valid %d, %d edges not of two faces, a face inside %d, %d faces, %.6f mm3, "
                "%d ribs broken, %d faces not covered",
                what.c_str(), solids, valid ? 1 : 0, open, inner ? 1 : 0, made.face_count(), g::volume(made), broken,
                bare);
  std::printf("%s\n", line);
  std::fflush(stdout);
  check(solids == 1 && valid && open == 0 && !inner && broken == 0 && bare == 0, line, __FILE__, __LINE__);
}

std::vector<TopoDS_Shape> shapes_of(const std::vector<const g::Shape*>& bodies) {
  std::vector<TopoDS_Shape> shapes;
  for (const g::Shape* body : bodies) {
    shapes.push_back(body->occt());
  }
  return shapes;
}

// Both joins of a layout, each checked.
void test_two_combines(const Layout& layout) {
  std::fprintf(stderr, "layout %s\n", layout.name);
  const g::ShapePtr first = rail("F4", layout.radius1, layout.height1, layout.turned);
  const g::ShapePtr second = rail("F5", layout.radius2, layout.height2, layout.turned);
  const std::vector<g::ShapePtr> bars = ribs(layout);
  std::vector<const g::Shape*> bodies = {first.get()};
  for (std::size_t k = bars.size(); k-- > 0;) {
    bodies.push_back(bars[k].get());
  }
  const g::ShapePtr one = g::unite(bodies);
  check_union(std::string(layout.name) + ", Combine1", layout, *one, shapes_of(bodies));
  const std::vector<const g::Shape*> two = {second.get(), one.get()};
  const g::ShapePtr both = g::unite(two);
  check_union(std::string(layout.name) + ", Combine2", layout, *both, shapes_of(two));
}

// The reported layout: the outer rail lower than the inner one by as much as
// its radius is larger, at the reported heights. Which way round the rails'
// paths and the ribs' run is not known from the report, and decides where the
// pipes' seams lie: each way is made. The last has the outer rail above the
// inner one: where the kernel lost a part of the last rib's section with the
// outer rail (port patch 8088), the second union had no solid.
void test_arched_ribs() {
  const Layout layouts[] = {
      {"arched", 0.35, 2.65, 2.65, 0.35, true, false, false},
      {"arched, ribs from the outer rail", 0.35, 2.65, 2.65, 0.35, true, true, false},
      {"arched, rails turned", 0.35, 2.65, 2.65, 0.35, true, false, true},
      {"arched, rails turned, ribs from the outer rail", 0.35, 2.65, 2.65, 0.35, true, true, true},
      {"arched up", 0.35, 0.0, 2.65, 2.3, true, false, false},
  };
  for (const Layout& layout : layouts) {
    guarded(layout.name, [&layout] { test_two_combines(layout); });
  }
}

// What has_inner_faces tells of two boxes: the face they share, left between
// them, lies inside; their union has none; nor has that of two boxes that touch
// along an edge (which then has four faces), nor a slit of 2e-4 mm, nor the band
// along which a rib only touches a plate.
// without_inner_faces takes that face out of one solid that has it, once or once
// for either side, and leaves the union; out of two solids that share it, it
// cannot, as neither is closed without it.
void test_a_face_inside_is_told() {
  namespace detail = g::detail;
  const auto box = [](double x, double y, double z) {
    return BRepPrimAPI_MakeBox(gp_Pnt(x, y, z), 1.0, 1.0, 1.0).Shape();
  };
  const auto together = [](const TopoDS_Shape& a, const TopoDS_Shape& b) {
    NCollection_List<TopoDS_Shape> both;
    both.Append(a);
    both.Append(b);
    BRepAlgoAPI_BuilderAlgo builder;
    builder.SetArguments(both);
    builder.Build();
    return builder.Shape();
  };
  const TopoDS_Shape first = box(0.0, 0.0, 0.0);
  const TopoDS_Shape beside = box(1.0, 0.0, 0.0);
  const TopoDS_Shape at_edge = box(1.0, 1.0, 0.0);
  const TopoDS_Shape sharing = together(first, beside);
  CHECK(detail::has_inner_faces(sharing, {first, beside}));
  CHECK(!detail::without_inner_faces(sharing, {first, beside}));
  const TopoDS_Shape joined = BRepAlgoAPI_Fuse(first, beside).Shape();
  CHECK(!detail::has_inner_faces(joined, {first, beside}));
  CHECK(!detail::without_inner_faces(joined, {first, beside}));
  for (const int sides : {1, 2}) {
    // One solid of all the faces of the two, the shared one so many times.
    BRep_Builder builder;
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    g::ShapeMap added;
    for (TopExp_Explorer it(sharing, TopAbs_FACE); it.More(); it.Next()) {
      if (!added.Contains(it.Current()) || sides == 2) {
        builder.Add(shell, it.Current());
      }
      added.Add(it.Current());
    }
    CHECK(added.Extent() == 11);
    TopoDS_Solid solid;
    builder.MakeSolid(solid);
    builder.Add(solid, shell);
    CHECK(detail::has_inner_faces(solid, {first, beside}));
    const std::optional<TopoDS_Shape> rest = detail::without_inner_faces(solid, {first, beside});
    CHECK(rest.has_value());
    if (rest) {
      const g::Shape whole(*rest);
      CHECK(whole.face_count() == 10);
      CHECK(not_closed(*rest) == 0);
      CHECK(BRepCheck_Analyzer(*rest).IsValid());
      CHECK(std::abs(g::volume(whole) - 2.0) < 1.0e-9);
      CHECK(!detail::has_inner_faces(*rest, {first, beside}));
    }
  }
  const TopoDS_Shape touching = BRepAlgoAPI_Fuse(first, at_edge).Shape();
  CHECK(!detail::has_inner_faces(touching, {first, at_edge}));
  CHECK(!detail::without_inner_faces(touching, {first, at_edge}));
  // The third box closes the corner but for a slit beside the first.
  const TopoDS_Shape third = box(0.0, 1.0002, 0.0);
  const TopoDS_Shape around = BRepAlgoAPI_Fuse(touching, third).Shape();
  CHECK(!detail::has_inner_faces(around, {first, at_edge, third}));
  // A plate and a rib whose underside is curved (radius 9), so that they touch
  // along a line: the band of 0.004 mm that the kernel takes for a face they
  // share does not lie inside. That of a rib with a flat underside 0.5 wide
  // between the same curves does.
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-2.0, -1.0, -1.0), gp_Pnt(2.0, 2.0, 0.0)).Shape();
  for (const double flat : {0.002, 0.25}) {
    BRepBuilderAPI_MakePolygon outline;
    const double curve[] = {0.4, 0.2, 0.1, 0.05, 0.02, 0.01, 0.0};
    for (const double x : curve) {
      outline.Add(gp_Pnt(-flat - x, 0.0, x * x / 18.0));
    }
    for (std::size_t k = std::size(curve); k-- > 0;) {
      outline.Add(gp_Pnt(flat + curve[k], 0.0, curve[k] * curve[k] / 18.0));
    }
    outline.Add(gp_Pnt(flat + 0.4, 0.0, 1.0));
    outline.Add(gp_Pnt(-flat - 0.4, 0.0, 1.0));
    outline.Close();
    const TopoDS_Shape rib =
        BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(0.0, 1.0, 0.0)).Shape();
    const TopoDS_Shape standing = together(plate, rib);
    // (The band's face is the one that both solids have.)
    g::ShapeMap faces;
    int uses = 0;
    for (TopExp_Explorer it(standing, TopAbs_FACE); it.More(); it.Next(), ++uses) {
      faces.Add(it.Current());
    }
    CHECK(uses == faces.Extent() + 1);
    CHECK(detail::has_inner_faces(standing, {plate, rib}) == (flat > 0.1));
  }
}

// A union that lost the last rib but for its stub in the rail, made here with
// a shorter rib: the check of the unions (detail::loses_part) tells it of that
// rib and of no other body, and in the second Combine of the body that is one
// tool by then. The unions that hold every rib pass.
void test_a_lost_rib_is_told(const Layout& layout) {
  namespace detail = g::detail;
  const g::ShapePtr first = rail("F4", layout.radius1, layout.height1);
  const g::ShapePtr second = rail("F5", layout.radius2, layout.height2);
  std::vector<g::ShapePtr> bars = ribs(layout);
  const auto joined = [&first](const std::vector<g::ShapePtr>& with) {
    std::vector<const g::Shape*> bodies = {first.get()};
    for (const g::ShapePtr& bar : with) {
      bodies.push_back(bar.get());
    }
    return g::unite(bodies);
  };
  const auto lacks = [](const g::Shape& body, const g::Shape& result) {
    detail::HeldSolids held(result.occt());
    return detail::loses_part(body.occt(), body.occt(), g::ShapeMap(), held, 1.0e-3);
  };
  const g::ShapePtr whole = joined(bars);
  std::vector<g::ShapePtr> stubbed = bars;
  Layout stub = layout;
  stub.radius2 = layout.radius1 + 0.2 * (layout.radius2 - layout.radius1);
  stub.height2 = layout.height1 + 0.2 * (layout.height2 - layout.height1);
  stubbed.back() = ribs(stub).back();
  const g::ShapePtr lossy = joined(stubbed);
  CHECK(!lacks(*first, *whole) && !lacks(*first, *lossy));
  for (std::size_t k = 0; k < bars.size(); ++k) {
    CHECK(lacks(*bars[k], *lossy) == (k + 1 == bars.size()));
  }
  // Of a union that holds every rib the lines through the points tell nearly
  // all: 16 points and more of each rib are asked of the rib and of the union,
  // and OCCT's classifier, which searches the whole of each free-form face again
  // for every point, of fewer than one a rib.
  const std::size_t before = detail::points_classified();
  for (const g::ShapePtr& bar : bars) {
    CHECK(!lacks(*bar, *whole));
  }
  const std::size_t classified = detail::points_classified() - before;
  std::printf("a lost rib: %zu points classified for %zu ribs\n", classified, bars.size());
  CHECK(classified < bars.size());
  CHECK(!lacks(*whole, *g::unite({second.get(), whole.get()})));
  CHECK(lacks(*whole, *g::unite({second.get(), lossy.get()})));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(combine_pipe_ribs) {
  const test::Layout layouts[] = {
      {"flat, outer first", 5.0, 0.0, 4.0, 0.0},    {"flat, small, inner first", 1.0, 0.0, 1.5, 0.0},
      {"upright", 5.0, 0.0, 5.0, 3.0},              {"leaning, outer first", 5.0, 0.0, 4.0, 2.0},
      {"leaning, small", 1.5, 0.0, 1.0, 0.7},       {"leaning, wide, inner first", 12.0, 9.0, 20.0, 0.0},
  };
  test::guarded("a face inside is told", test::test_a_face_inside_is_told);
  test::guarded("arched ribs", test::test_arched_ribs);
  test::guarded("a lost rib is told", [&layouts] { test::test_a_lost_rib_is_told(layouts[0]); });
  for (const test::Layout& layout : layouts) {
    test::guarded(layout.name, [&layout] { test::test_two_combines(layout); });
  }
  return test::failures == 0 ? 0 : 1;
}
