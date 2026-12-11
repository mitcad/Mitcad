// SPDX-License-Identifier: MIT
// A rounding whose contact leaves its wall across the wall's bottom edge
// short of the chain's end, cut by the bottom (port patch 4265,
// mitcad#4265), on a body built by MitCad's own extrusion, bevels and
// roundings.
//
// A keyhole-shaped body 3 high: a round head of radius 3.5 with a hole of
// radius 1.5 and a stem 2 wide (x -1..1) running from it along -y. The
// hole's bottom edge and the rim's bottom edge are each bevelled with 1, so
// that the two bevels meet on the circle of radius 2.5 at z = 0 and the head
// keeps no bottom face; the rim's bevel is rounded into the rim with 2; the
// hole's top and the rim's top are rounded with 1 (one torus). Then the
// concave edges where each stem wall meets the head (the wall's edges with
// the rim's bevel, the rim's rounding, the rim and the top torus) are
// rounded with 1, one tangent chain each side.
//
// At the bottom each chain ends at a vertex of four faces: the wall, the
// rim's bevel, the hole's bevel and the bottom. The ball's contact on the
// wall leaves the wall across its bottom edge (z = 0) at y = -3.323, short
// of the end at y = -2.291; from there on the rounding lies on the wall's
// plane continued below z = 0 and is cut by the bottom's plane, the bottom
// face growing up to the cut. Before the patch the piece before that point
// was carried on with its wall contact held at the crossing and only the
// last piece was cut, off the plane: edges with tolerances of 0.22 and
// 0.44 mm, faces reaching z = -0.29, 0.94 mm3 added where the stored design
// the body comes from adds 0.592. With both pieces cut, the vertex where the
// contact leaves the wall keeps the tolerance of the curves that end there,
// not the 0.42 mm that covered the gap where the two pieces were joined.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The volume the junction's rounding adds on both sides: the stored
// design's (its history's bodies before and after the rounding).
constexpr double kAdded = 0.592;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
    ++n;
  }
  return n;
}

Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

// The keyhole's outline (the head's arc from the stem's right wall round to
// its left wall, the stem down to y = -10) with the hole, extruded 3.
ShapePtr keyhole() {
  const double foot = -std::sqrt(3.5 * 3.5 - 1.0);
  Segment arc;
  arc.name = "c1";
  arc.kind = SegmentKind::Arc;
  arc.center = gp_Pnt2d(0.0, 0.0);
  arc.radius = 3.5;
  arc.start_angle = std::atan2(foot, 1.0);
  arc.end_angle = std::atan2(foot, -1.0) + 2.0 * kPi;
  Segment hole;
  hole.name = "c2";
  hole.kind = SegmentKind::Circle;
  hole.center = gp_Pnt2d(0.0, 0.0);
  hole.radius = 1.5;
  Region region;
  region.name = "r{c1,l1,l2,l3,c2}";
  region.loops.push_back(Loop{{arc, line("l1", -1.0, foot, -1.0, -10.0), line("l2", -1.0, -10.0, 1.0, -10.0),
                               line("l3", 1.0, -10.0, 1.0, foot)}});
  region.loops.push_back(Loop{{hole}});
  ExtrudeSpec spec;
  spec.feature = "F1";
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = 3.0;
  return extrude(spec);
}

// The name of the body's edge through `point` (within 1e-6); empty if none.
std::string edge_through(const Shape& body, const gp_Pnt& point) {
  const TopoDS_Shape vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    BRepExtrema_DistShapeShape distance(vertex, edge);
    if (distance.IsDone() && distance.Value() < 1e-6) {
      return body.edge_name(e);
    }
  }
  std::printf("  no edge through (%g %g %g)\n", point.X(), point.Y(), point.Z());
  return std::string();
}

// The edges where the stem's walls (x = -1 and x = 1) meet the head: on a
// wall's plane, not horizontal, wholly at y > -3.5.
std::vector<std::string> junction_edges(const Shape& body) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    double x = 0.0;
    double ymin = 1e9;
    double zmin = 1e9;
    double zmax = -1e9;
    bool on_wall = true;
    for (int i = 0; i <= 8; ++i) {
      const gp_Pnt p =
        curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 8.0);
      if (i == 0) {
        x = p.X();
      }
      on_wall = on_wall && std::abs(std::abs(p.X()) - 1.0) < 1e-7 && std::abs(p.X() - x) < 1e-7;
      ymin = std::min(ymin, p.Y());
      zmin = std::min(zmin, p.Z());
      zmax = std::max(zmax, p.Z());
    }
    if (on_wall && ymin > -3.5 && zmax - zmin > 1e-3) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

// The faces of `shape` on the plane z = 0: their number and total area.
double bottom_area(const TopoDS_Shape& shape, int& faces) {
  faces = 0;
  double area = 0.0;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(ex.Current()));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (std::abs(plane.Axis().Direction().Z()) > 1.0 - 1e-9 && std::abs(plane.Location().Z()) < 1e-9 &&
        std::abs(plane.Distance(gp_Pnt(0.0, 0.0, 0.0))) < 1e-9) {
      ++faces;
      area += area_of(ex.Current());
    }
  }
  return area;
}

double lowest_z(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  return box.IsVoid() ? 0.0 : box.CornerMin().Z();
}

// The largest tolerance of the edges and vertices lying wholly below
// `below` (all of them with a large `below`).
double largest_tolerance(const TopoDS_Shape& shape, double below = 1e9) {
  double worst = 0.0;
  for (const TopAbs_ShapeEnum type : {TopAbs_EDGE, TopAbs_VERTEX}) {
    for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
      Bnd_Box box;
      BRepBndLib::Add(ex.Current(), box, false);
      if (box.IsVoid() || box.CornerMax().Z() > below) {
        continue;
      }
      worst = std::max(worst, type == TopAbs_EDGE ? BRep_Tool::Tolerance(TopoDS::Edge(ex.Current()))
                                                  : BRep_Tool::Tolerance(TopoDS::Vertex(ex.Current())));
    }
  }
  return worst;
}

// Writes `shape` as `<folder>/<name>.brep` when MITCAD_KEYHOLE_BREP_DIR
// names a folder (for looking at a failing step's body).
void write_step(const TopoDS_Shape& shape, const char* name) {
  std::string folder;
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_KEYHOLE_BREP_DIR") == 0 && value != nullptr) {
    folder = value;
  }
  std::free(value);
#else
  if (const char* value = std::getenv("MITCAD_KEYHOLE_BREP_DIR")) {
    folder = value;
  }
#endif
  if (folder.empty()) {
    return;
  }
  const std::string path = folder + "/" + name + ".brep";
  std::printf("  wrote %s: %s\n", path.c_str(), BRepTools::Write(shape, path.c_str()) ? "yes" : "no");
}

// The body before the junction's rounding, built in the stored design's
// order; null where a step fails (a failed check).
ShapePtr dressed_head() {
  ShapePtr body = keyhole();
  CHECK(body != nullptr);
  if (!body) {
    return nullptr;
  }
  ChamferSpec bevel;
  bevel.distance = 1.0;
  struct Step {
    const char* feature;
    gp_Pnt through;
    bool chamfer;
    double size;
  };
  const Step steps[] = {
    {"F2", gp_Pnt(0.0, 1.5, 3.0), false, 1.0}, // the hole's top
    {"F3", gp_Pnt(0.0, 1.5, 0.0), true, 1.0},  // the hole's bottom edge
    {"F4", gp_Pnt(0.0, 3.5, 0.0), true, 1.0},  // the rim's bottom edge
    {"F5", gp_Pnt(0.0, 3.5, 1.0), false, 2.0}, // the rim's bevel into the rim
    {"F6", gp_Pnt(0.0, 3.5, 3.0), false, 1.0}, // the rim's top
  };
  for (const Step& step : steps) {
    const std::string edge = edge_through(*body, step.through);
    CHECK(!edge.empty());
    if (edge.empty()) {
      return nullptr;
    }
    if (step.chamfer) {
      bevel.distance = step.size;
      body = chamfer(step.feature, *body, std::vector<std::string>{edge}, bevel);
    } else {
      body = fillet(step.feature, *body, std::vector<std::string>{edge}, step.size);
    }
    CHECK(body != nullptr && BRepCheck_Analyzer(body->occt()).IsValid());
    if (!body) {
      return nullptr;
    }
    std::printf("  %s: lowest z %.3g, largest tolerance %.3g\n", step.feature, lowest_z(body->occt()),
                largest_tolerance(body->occt()));
    write_step(body->occt(), step.feature);
  }
  // (The two bevels meet at z = 0: the head keeps no bottom face, the
  // bottom is the stem's alone; the box takes in the faces' tolerances of
  // 1e-7.)
  CHECK(lowest_z(body->occt()) > -1e-6);
  return body;
}

void test_junction_rounded() {
  const ShapePtr body = dressed_head();
  if (!body) {
    return;
  }
  const std::vector<std::string> edges = junction_edges(*body);
  std::printf("  %zu junction edges\n", edges.size());
  CHECK(edges.size() == 8);
  int bottom_faces_before = 0;
  const double bottom_before = bottom_area(body->occt(), bottom_faces_before);
  CHECK(bottom_faces_before == 1);
  const ShapePtr made = fillet("F7", *body, edges, 1.0);
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const TopoDS_Shape& result = made->occt();
  const double added = volume_of(result) - volume_of(body->occt());
  int bottom_faces = 0;
  const double bottom = bottom_area(result, bottom_faces);
  std::printf("  rounded: %d faces, added %.6f (stored %.3f), lowest z %.6f, largest tolerance %.3g (below z = 1.5: "
              "%.3g), bottom %.6f (before %.6f)\n",
              count_of(result, TopAbs_FACE), added, kAdded, lowest_z(result), largest_tolerance(result),
              largest_tolerance(result, 1.5), bottom, bottom_before);
  CHECK(count_of(result, TopAbs_SOLID) == 1);
  CHECK(BRepCheck_Analyzer(result).IsValid());
  // (Within 0.01: the geometry kernel's rounding of the import's replay of
  // the design adds 0.599, its top end, where the walls' contacts leave
  // them across their top edges and the stem's top cuts the rounding
  // nearly tangentially along the top torus's rim, an edge of 0.002 mm.
  // Before the fix the volume was as close; what was wrong is below.)
  CHECK(std::abs(added - kAdded) <= 0.01);
  // (Nothing below the bottom: the rounding ends on its plane.)
  CHECK(lowest_z(result) > -1e-6);
  // (Tight edges and vertices at the bottom end: no piece carried on with
  // a contact held still, no cut ending off the bottom's plane. Before:
  // 0.22 and 0.44 mm, vertices 0.63 mm. Over the whole body nothing near
  // a tenth of the radius.)
  CHECK(largest_tolerance(result, 1.5) <= 1e-3);
  CHECK(largest_tolerance(result) <= 1e-2);
  // (The bottom grown up to the cut on both sides, still one face.)
  CHECK(bottom_faces == 1);
  CHECK(bottom > bottom_before + 1e-4);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_keyhole_junction_end) {
  test::guarded("test_junction_rounded", test::test_junction_rounded);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
