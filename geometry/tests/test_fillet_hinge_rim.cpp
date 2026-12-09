// SPDX-License-Identifier: MIT
// A hinge barrel's end rim rounded with 0.8 (GitHub mitcad/Mitcad#1319,
// mitcad#3796). The report's Fillet (one edge, constant 0.8, tangent (G1),
// tangent chain on, rolling ball corners) on the open arc where the
// barrel's end face meets its cylinder, beside the leaf, was refused: "the
// geometry kernel leaves a corner of the rounding open, its gap hidden by a
// vertex tolerance". No design was attached; the bodies are rebuilt from
// the report's picture (hinge_barrel.hpp): the leaf, the barrel with its
// flat bevelled bottom, the knuckle notch in front of the end face, the
// countersunk hole; the rim's start beside the leaf as a concave arc into
// the leaf's top (the notch's side beside the barrel's foot or in the leaf
// past the arc) or as a valley below the leaf's sharp top edge.
//
// For each body the rim rounded with 0.8 (selected alone, the tangent chain
// growing it):
// - builds, without error;
// - valid by OCCT's checker, one closed solid;
// - no vertex tolerance inflated (detail::inflated_vertices finds none: a
//   corner whose gap a tolerance would hide), nor above ten times what its
//   edges need from 0.01 mm up (hidden_gaps), and none above 0.1 mm. (Where the
//   chain runs on into the leaf, the corner face closing the rounding at
//   the bevel is approximated within 0.03 mm, its edges' ends up to
//   0.016 mm off their vertices, which carry 0.06: covered, not hidden.)
// - the material it takes away that of a 0.8 rounding along its chain,
//   within 10 % (expected_removed);
// - its faces named after the rim's edge (F6:fillet(<rim>));
// - built again from the same input (a recompute), the same result: the
//   same faces and volume.
//
// With the knuckle notch's inner corner rounded first with 0.3 (as the
// picture's small roundings), the rim's tangent chain runs on through that
// rounding along the notch side's edge with the barrel. That side lies 2 mm
// from the barrel's axis: a ball touching it and the barrel from inside has
// at most (3.5 - 2) / 2 = 0.75, so no rounding of 0.8 exists along the
// chain. The refusal stands, saying that no ball of the radius touches both
// faces there and naming that edge first (no_ball_fits, dressup.cpp); a
// rounding of 0.5 builds on it, valid and closed.
//
// Where a check fails, the vertices and edges whose tolerances are above
// 0.01 are printed with what their edges need, and where a rounding fails
// that should build, the kernel's own rounding of the rim at 0.8, 0.5 and
// 0.3 with its contours' states.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "../src/util.hpp"
#include "bundled_test.hpp"
#include "hinge_barrel.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;
using hinge_barrel::Kind;

constexpr double kRounding = 0.8;
// Above this, a tolerance is printed (the import's geometric tolerance).
constexpr double kTolerance = 0.01;
// No vertex tolerance above this (an eighth of the rounding's radius).
constexpr double kMaxTolerance = 0.1;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

// One solid whose shells are all closed.
bool one_closed_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shells(solid.Current(), TopAbs_SHELL); shells.More(); shells.Next()) {
      if (!BRep_Tool::IsClosed(shells.Current())) {
        return false;
      }
    }
  }
  return solids == 1;
}

double max_vertex_tolerance(const TopoDS_Shape& shape) {
  double worst = 0.0;
  for (TopExp_Explorer ex(shape, TopAbs_VERTEX); ex.More(); ex.Next()) {
    worst = std::max(worst, BRep_Tool::Tolerance(TopoDS::Vertex(ex.Current())));
  }
  return worst;
}

int faces_containing(const Shape& shape, const std::string& text) {
  int n = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.find(text) != std::string::npos) {
        ++n;
        break;
      }
    }
  }
  return n;
}

// The material a 0.8 rounding takes away along its chain: the corner's
// section, (1 - pi/4) 0.8^2 = 0.1374 mm^2 on the right-angled edges of the
// end face, times the length of the path its centroid (0.179 from the
// edge) runs: on the rim (radius 3.5) 3.321 / 3.5 of the rim's length, on
// a concave arc of radius r (r + 0.179) / r of the arc's length.
// - Notch at -2: the rim from -20 degrees to where the notch's side cuts it
//   (x -2, 124.8 degrees), 8.85 mm: 1.154.
// - Notch at -6: the rim to the concave arc (173.6 degrees), 11.83 mm,
//   1.542; the arc of 1 over 83.6 degrees, 1.459 mm, 0.236; the leaf's top
//   from x -4.472 to the notch's side at -6, 1.528 mm, 0.210: 1.989.
// - Valley: the rim to the arc of 0.6 (197.0 degrees), 13.26 mm, 1.729;
//   the arc over 107.0 degrees, 1.121 mm, 0.200; the floor from x -3.921 to
//   the wall at -4.5, 0.579 mm, 0.080: 2.008.
double expected_removed(Kind kind, double notch) {
  if (kind == Kind::Valley) {
    return 2.008;
  }
  return notch < -4.0 ? 1.989 : 1.154;
}

// What `edge`'s ends need at `vertex`: its curve's and its p-curves' ends'
// distance from the vertex (as detail::inflated_vertices measures it).
double end_gap(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex,
               const NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>&
                   faces_of) {
  if (BRep_Tool::Degenerated(edge)) {
    return 0.0;
  }
  const gp_Pnt at = BRep_Tool::Pnt(vertex);
  const double t = BRep_Tool::Parameter(vertex, edge);
  double gap = 0.0;
  double first = 0.0;
  double last = 0.0;
  if (const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last); !curve.IsNull()) {
    gap = std::max(gap, curve->Value(t).Distance(at));
  }
  const int index = faces_of.FindIndex(edge);
  if (index != 0) {
    for (const TopoDS_Shape& f : faces_of(index)) {
      const TopoDS_Face& face = TopoDS::Face(f);
      const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
      if (!pcurve.IsNull()) {
        const gp_Pnt2d uv = pcurve->Value(t);
        gap = std::max(gap, BRep_Tool::Surface(face)->Value(uv.X(), uv.Y()).Distance(at));
      }
    }
  }
  return gap;
}

// The vertices of `shape` whose tolerances are above ten times what their
// edges need (their tolerances and their ends' gaps, as
// detail::inflated_vertices measures it), from the import's geometric
// tolerance (0.01 mm) up rather than from 1 mm: a gap within 0.01 hides
// nothing (the kernel's own 0.0001 on vertices of a rounding whose edges
// meet exactly, beside the small rounding, is no gap).
int hidden_gaps(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_of;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, edges_of);
  int count = 0;
  for (int i = 1; i <= edges_of.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(edges_of.FindKey(i));
    if (BRep_Tool::Tolerance(vertex) <= kTolerance) {
      continue;
    }
    double needed = 0.0;
    for (const TopoDS_Shape& e : edges_of(i)) {
      const TopoDS_Edge& edge = TopoDS::Edge(e);
      needed = std::max({needed, BRep_Tool::Tolerance(edge), end_gap(edge, vertex, faces_of)});
    }
    if (BRep_Tool::Tolerance(vertex) > 10.0 * (1.01 * needed + Precision::Confusion())) {
      const gp_Pnt at = BRep_Tool::Pnt(vertex);
      std::printf("  vertex at (%.4f, %.4f, %.4f): tolerance %.3e, its edges need %.3e\n", at.X(), at.Y(), at.Z(),
                  BRep_Tool::Tolerance(vertex), needed);
      ++count;
    }
  }
  return count;
}

// The vertices and edges of `made` whose tolerances are above 0.01, with
// their edges' names, tolerances and end gaps.
void print_tolerances(const Shape& made) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(made.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(made.occt(), TopAbs_VERTEX, vertices);
  for (int i = 1; i <= vertices.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(vertices(i));
    const double tolerance = BRep_Tool::Tolerance(vertex);
    if (tolerance <= kTolerance) {
      continue;
    }
    const gp_Pnt at = BRep_Tool::Pnt(vertex);
    std::printf("  vertex at (%.4f, %.4f, %.4f): tolerance %.3e\n", at.X(), at.Y(), at.Z(), tolerance);
    for (int e = 0; e < made.edge_count(); ++e) {
      const TopoDS_Edge& edge = made.edge(e);
      TopoDS_Vertex first;
      TopoDS_Vertex last;
      TopExp::Vertices(edge, first, last);
      if (!first.IsSame(vertex) && !last.IsSame(vertex)) {
        continue;
      }
      std::printf("    edge %s: tolerance %.3e, its end %.3e off\n", made.edge_name(e).c_str(),
                  BRep_Tool::Tolerance(edge), end_gap(edge, vertex, faces_of));
    }
  }
  for (int e = 0; e < made.edge_count(); ++e) {
    const double tolerance = BRep_Tool::Tolerance(made.edge(e));
    if (tolerance > kTolerance) {
      const gp_Pnt at = BRep_Tool::Degenerated(made.edge(e)) ? gp_Pnt() : hinge_barrel::middle(made.edge(e));
      std::printf("  edge %s: tolerance %.3e, its middle (%.4f, %.4f, %.4f)\n", made.edge_name(e).c_str(), tolerance,
                  at.X(), at.Y(), at.Z());
    }
  }
}

// The kernel's own rounding of the rim (its chain grown by the kernel) at
// `r`: whether it is done, its contours' states, the faulty contours'
// computed surfaces and the faulty vertices.
void print_kernel_rounding(const Shape& body, int rim, double r) {
  try {
    OCC_CATCH_SIGNALS
    BRepBuilderAPI_Copy copier(body.occt());
    BRepFilletAPI_MakeFillet maker(copier.Shape());
    maker.Add(r, TopoDS::Edge(copier.Modified(body.edge(rim)).First()));
    maker.Build();
    std::printf("  kernel %.2f: done %d", r, maker.IsDone() ? 1 : 0);
    for (int c = 1; c <= maker.NbContours(); ++c) {
      std::printf(", contour %d: %d edges, state %d", c, maker.NbEdges(c), static_cast<int>(maker.StripeStatus(c)));
    }
    if (maker.IsDone()) {
      std::printf(", valid %d, largest vertex tolerance %.3e\n", BRepCheck_Analyzer(maker.Shape()).IsValid() ? 1 : 0,
                  max_vertex_tolerance(maker.Shape()));
      return;
    }
    std::printf(", %d faulty contours, %d faulty vertices, partial result %d\n", maker.NbFaultyContours(),
                maker.NbFaultyVertices(), maker.HasResult() ? 1 : 0);
    for (int i = 1; i <= maker.NbFaultyContours(); ++i) {
      const int c = maker.FaultyContour(i);
      std::printf("    faulty contour %d: %d surfaces computed\n", c, maker.NbComputedSurfaces(c));
      for (int ie = 1; ie <= maker.NbEdges(c); ++ie) {
        const gp_Pnt at = hinge_barrel::middle(maker.Edge(c, ie));
        std::printf("      edge %d middle (%.4f, %.4f, %.4f)\n", ie, at.X(), at.Y(), at.Z());
      }
    }
    for (int i = 1; i <= maker.NbFaultyVertices(); ++i) {
      const gp_Pnt at = BRep_Tool::Pnt(maker.FaultyVertex(i));
      std::printf("    faulty vertex at (%.4f, %.4f, %.4f)\n", at.X(), at.Y(), at.Z());
    }
  } catch (const Standard_Failure& failure) {
    std::printf("  kernel %.2f: throws %s\n", r, failure.what());
  }
}

ShapePtr rounded_rim(const Shape& body, const std::string& rim, double r = kRounding, bool chain = true) {
  FilletSet set;
  set.edges = {rim};
  set.size = FilletSize::Constant;
  set.radius = r;
  set.curvature = false;
  set.tangent_chain = chain;
  return fillet("F6", body, {set}, true);
}

// Where the rounding of `rim` fails: the kernel's own rounding and MitCad's
// at smaller radii and with its own chain off.
void print_failure(const Shape& body, int rim) {
  const std::string name = body.edge_name(rim);
  std::printf("  the rim: %s\n", name.c_str());
  for (const double r : {kRounding, 0.5, 0.3}) {
    print_kernel_rounding(body, rim, r);
  }
  const auto attempt = [&body, &name](double r, bool chain) {
    try {
      const ShapePtr made = rounded_rim(body, name, r, chain);
      std::printf("  MitCad %.2f, own chain %d: valid %d, largest vertex tolerance %.3e\n", r, chain ? 1 : 0,
                  BRepCheck_Analyzer(made->occt()).IsValid() ? 1 : 0, max_vertex_tolerance(made->occt()));
    } catch (const std::exception& error) {
      std::printf("  MitCad %.2f, own chain %d: fails: %s\n", r, chain ? 1 : 0, error.what());
    }
  };
  attempt(kRounding, false);
  attempt(0.5, true);
  attempt(0.3, true);
}

// The checks every rounding of the rim that builds passes: valid, one
// closed solid, no tolerance hiding a gap, none above 0.1 mm.
void check_sound(const char* name, const Shape& made) {
  const bool valid = BRepCheck_Analyzer(made.occt()).IsValid();
  const int inflated = detail::inflated_vertices(made.occt(), false);
  const double tolerance = max_vertex_tolerance(made.occt());
  std::printf("%s: valid %d, inflated vertices %d, largest vertex tolerance %.2e, %d faces\n", name, valid ? 1 : 0,
              inflated, tolerance, made.face_count());
  CHECK(valid);
  CHECK(one_closed_solid(made.occt()));
  CHECK(inflated == 0);
  CHECK(hidden_gaps(made.occt()) == 0);
  CHECK(tolerance <= kMaxTolerance);
  if (tolerance > kMaxTolerance) {
    print_tolerances(made);
  }
}

// The small rounding of the knuckle notch's inner corner first; then the
// rim's 0.8 refused where no ball of it touches the notch's side and the
// barrel, 0.5 built.
constexpr double kNotch = -2.0;

void check_small_roundings() {
  const char* name = "blend, notch at -2, small roundings";
  ShapePtr body = hinge_barrel::hinge(Kind::Blend, kNotch, true);
  FilletSet set;
  for (const int e : hinge_barrel::small_edges(*body, Kind::Blend, kNotch)) {
    set.edges.push_back(body->edge_name(e));
  }
  CHECK(set.edges.size() == 1);
  set.radius = 0.3;
  set.tangent_chain = false;
  body = fillet("F5", *body, {set}, true);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const std::vector<int> rim = hinge_barrel::rim_of(*body);
  // The notch side's edge with the barrel: along y at x -2 on the circle.
  const std::vector<int> side = hinge_barrel::edges_where(*body, [](const gp_Pnt& p) {
    return std::abs(p.X() - kNotch) < 1e-6 && std::abs(hinge_barrel::from_axis(p) - hinge_barrel::kRadius) < 1e-6;
  });
  CHECK(rim.size() == 1);
  CHECK(side.size() == 1);
  if (rim.size() != 1 || side.size() != 1) {
    return;
  }
  const std::string rim_name = body->edge_name(rim.front());
  const std::string side_name = body->edge_name(side.front());
  try {
    (void)rounded_rim(*body, rim_name);
    std::printf("%s: the rounding of 0.8 builds\n", name);
    CHECK(false);
  } catch (const std::exception& error) {
    const std::string said = error.what();
    std::printf("%s: refused: %s\n", name, said.c_str());
    CHECK(said.find("no ball of the radius touches both faces") != std::string::npos);
    CHECK(said.find("\"places\":[{\"kind\":\"edge\",\"name\":\"" + side_name + "\"}") != std::string::npos);
  }
  try {
    const ShapePtr made = rounded_rim(*body, rim_name, 0.5);
    check_sound("blend, notch at -2, small roundings, 0.5", *made);
    CHECK(faces_containing(*made, "F6:fillet(" + rim_name + ")") >= 1);
  } catch (const std::exception&) {
    std::printf("%s: the rounding of 0.5 fails\n", name);
    print_failure(*body, rim.front());
    throw;
  }
}

void check_case(const char* name, Kind kind, double notch) {
  ShapePtr body = hinge_barrel::hinge(kind, notch, true);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const std::vector<int> rim = hinge_barrel::rim_of(*body);
  CHECK(rim.size() == 1);
  if (rim.size() != 1) {
    return;
  }
  const std::string rim_name = body->edge_name(rim.front());
  CHECK(!rim_name.empty());
  const double before = volume_of(body->occt());

  ShapePtr made;
  try {
    made = rounded_rim(*body, rim_name);
  } catch (const std::exception&) {
    std::printf("%s: the rounding fails\n", name);
    print_failure(*body, rim.front());
    throw;
  }
  check_sound(name, *made);
  const double removed = before - volume_of(made->occt());
  const double expected = expected_removed(kind, notch);
  std::printf("%s: removed %.6f mm^3 (expected %.3f)\n", name, removed, expected);
  CHECK(std::abs(removed - expected) <= 0.1 * expected);
  CHECK(faces_containing(*made, "F6:fillet(" + rim_name + ")") >= 1);

  // Recomputed from the same input: the same result.
  const ShapePtr again = rounded_rim(*body, rim_name);
  CHECK(again->face_count() == made->face_count());
  CHECK(std::abs(volume_of(again->occt()) - volume_of(made->occt())) < 1e-6);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_hinge_rim) {
  test::guarded("concave arc, notch beside the barrel's foot",
                [] { test::check_case("blend, notch at -2", hinge_barrel::Kind::Blend, -2.0); });
  test::guarded("concave arc, notch in the leaf",
                [] { test::check_case("blend, notch at -6", hinge_barrel::Kind::Blend, -6.0); });
  test::guarded("valley", [] { test::check_case("valley", hinge_barrel::Kind::Valley, hinge_barrel::kWall); });
  test::guarded("concave arc, small roundings first", [] { test::check_small_roundings(); });
  if (test::failures == 0) {
    std::puts("test_fillet_hinge_rim: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
