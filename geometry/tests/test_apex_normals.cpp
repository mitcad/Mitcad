// SPDX-License-Identifier: MIT
// A cone's tip in the view's meshes (mitcad#5624): the reporter revolved a
// quad from (-60, +-32.5) to (0, +-0.5) whose edge (0, -0.5)-(0, 0.5) lies
// on the Y axis, a full turn about Y, and saw creases and a kink in the
// shading at both cones' tips that the exports did not have. OCCT's mesher
// gives an apex only the two ends of its degenerated edge as nodes, each a
// corner of about half a turn of triangles, and OCCT's presentations gave
// each the average of its triangles' normals. The view's meshes now have a
// node at the apex for each triangle there (io::split_apex_nodes), with
// the surface's normal beside the apex at the triangle's place round it
// (io::set_apex_normals), and face_meshes does the same on its copy.
//
// Checked on the reporter's body and on the Cone primitive with a top
// radius of 0: the triangles and their corners as they were, every apex
// node a corner of one triangle, its normal the generator's at the
// triangle's place, the other nodes' normals as OCCT computes them, a
// second split adding nothing, mesh_in_place splitting as it meshes, and
// face_meshes' normals at the apex the generator's. A sphere (poles with
// one normal) is left as it is. The normals OCCT gave the apex before are
// printed, not checked.
//   test_geometry_base apex_normals

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <optional>
#include <string>
#include <vector>

#include <BRepLib_ToolTriangulatedShape.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_XY.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/revolve.hpp"
#include "mitcad/io/apex_mesh.hpp"
#include "mitcad/io/face_mesh.hpp"
#include "mitcad/io/mesh.hpp"

namespace {

namespace g = mitcad::geometry;
namespace io = mitcad::io;

constexpr double kPi = 3.14159265358979323846;
// How far an apex node's normal may be from the generator's (radians).
constexpr double kGenerator = 1e-3;
// face_meshes' at a vertex: compared with the mean of its triangle's other
// corners' normals, the generator's within a fraction of a degree.
constexpr double kFaceMeshes = 0.25 * kPi / 180.0;

// The view's meshes' options (app/view/ViewTessellation.hpp's at their
// smallest deviation).
io::MeshOptions view_options() {
  io::MeshOptions options{0.01, 12.0 * kPi / 180.0, false, 20000, false, false};
  options.interior_angle = 15.0 * kPi / 180.0;
  options.hold_face_triangles = true;
  return options;
}

g::Segment line(const char* name, double x0, double y0, double x1, double y1) {
  g::Segment segment;
  segment.name = name;
  segment.kind = g::SegmentKind::Line;
  segment.start = gp_Pnt2d(x0, y0);
  segment.end = gp_Pnt2d(x1, y1);
  return segment;
}

// The reporter's Body1: Sketch1 on XY, Revolve1 a full turn about Y, a
// cylinder of radius 60 mm with two conical recesses whose tips lie on the
// axis at y = -0.5 and y = 0.5.
TopoDS_Shape reported_body() {
  g::Region region;
  region.name = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
  region.loops.push_back(g::Loop{{line("c1[c4,c2]", -60.0, -32.5, -60.0, 32.5),
                                   line("c2[c1,c3]", -60.0, 32.5, 0.0, 0.5),
                                   line("c3[c2,c4]", 0.0, 0.5, 0.0, -0.5),
                                   line("c4[c3,c1]", 0.0, -0.5, -60.0, -32.5)}});
  g::RevolveSpec spec;
  spec.feature = "F2";
  spec.regions = {region};
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0));
  spec.angle1 = 2.0 * kPi;
  return g::revolve(spec)->occt();
}

// The Cone primitive with a top radius of 0: 30 mm at its base, 40 mm high.
TopoDS_Shape cone_primitive() { return BRepPrimAPI_MakeCone(30.0, 0.0, 40.0).Shape(); }

std::vector<TopoDS_Face> faces_of(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> map;
  TopExp::MapShapes(shape, TopAbs_FACE, map);
  std::vector<TopoDS_Face> faces;
  for (int i = 1; i <= map.Extent(); ++i) {
    faces.push_back(TopoDS::Face(map(i)));
  }
  return faces;
}

occ::handle<Poly_Triangulation> mesh_of(const TopoDS_Face& face) {
  TopLoc_Location location;
  return BRep_Tool::Triangulation(face, location);
}

// The surface as the triangulation's nodes and OCCT's nodal normals have it.
occ::handle<Geom_Surface> bare_surface(const TopoDS_Face& face) {
  return BRep_Tool::Surface(TopoDS::Face(face.Located(TopLoc_Location())));
}

bool at_point(const occ::handle<Poly_Triangulation>& mesh, int node, const std::vector<gp_Pnt>& apexes) {
  return std::any_of(apexes.begin(), apexes.end(),
                     [&](const gp_Pnt& apex) { return mesh->Node(node).Distance(apex) < 1e-6; });
}

// The surface's normal at the mean of a triangle's corners off the apex: a
// regular point on the generator of the triangle's place round it.
std::optional<gp_Dir> generator_normal(const occ::handle<Geom_Surface>& surface,
                                       const occ::handle<Poly_Triangulation>& mesh, const int (&corners)[3],
                                       const std::vector<bool>& apex) {
  gp_XY sum(0.0, 0.0);
  int count = 0;
  for (const int corner : corners) {
    if (!apex[static_cast<std::size_t>(corner)]) {
      sum += mesh->UVNode(corner).XY();
      ++count;
    }
  }
  if (count == 0) {
    return std::nullopt;
  }
  sum /= count;
  gp_Pnt point;
  gp_Vec du;
  gp_Vec dv;
  surface->D1(sum.X(), sum.Y(), point, du, dv);
  const gp_Vec normal = du.Crossed(dv);
  if (normal.Magnitude() < 1e-12) {
    return std::nullopt;
  }
  return gp_Dir(normal);
}

double area_of(const occ::handle<Poly_Triangulation>& mesh, int t) {
  int a = 0;
  int b = 0;
  int c = 0;
  mesh->Triangle(t).Get(a, b, c);
  return 0.5 * gp_Vec(mesh->Node(a), mesh->Node(b)).Crossed(gp_Vec(mesh->Node(a), mesh->Node(c))).Magnitude();
}

// A face's triangles by their corners' places, in their order.
std::vector<std::vector<double>> triangle_places(const occ::handle<Poly_Triangulation>& mesh) {
  std::vector<std::vector<double>> places;
  for (int t = 1; t <= mesh->NbTriangles(); ++t) {
    int corners[3] = {0, 0, 0};
    mesh->Triangle(t).Get(corners[0], corners[1], corners[2]);
    std::vector<double> place;
    for (const int corner : corners) {
      const gp_Pnt p = mesh->Node(corner);
      place.insert(place.end(), {p.X(), p.Y(), p.Z()});
    }
    places.push_back(place);
  }
  return places;
}

// The faces with nodes at an apex, checked after the split.
struct ApexFace {
  occ::handle<Poly_Triangulation> mesh;
  TopoDS_Face face;
  int nodes_before = 0;
  std::vector<std::vector<double>> places_before;
  std::vector<gp_Dir> normals_before; // OCCT's, on the triangulation as meshed
};

// How many triangles with area each node is a corner of.
std::vector<int> uses_of(const occ::handle<Poly_Triangulation>& mesh) {
  std::vector<int> uses(static_cast<std::size_t>(mesh->NbNodes()) + 1, 0);
  for (int t = 1; t <= mesh->NbTriangles(); ++t) {
    if (area_of(mesh, t) <= 1e-12) {
      continue;
    }
    int corners[3] = {0, 0, 0};
    mesh->Triangle(t).Get(corners[0], corners[1], corners[2]);
    for (const int corner : corners) {
      ++uses[static_cast<std::size_t>(corner)];
    }
  }
  return uses;
}

std::vector<bool> apex_flags(const occ::handle<Poly_Triangulation>& mesh, const std::vector<gp_Pnt>& apexes) {
  std::vector<bool> flags(static_cast<std::size_t>(mesh->NbNodes()) + 1, false);
  for (int n = 1; n <= mesh->NbNodes(); ++n) {
    flags[static_cast<std::size_t>(n)] = at_point(mesh, n, apexes);
  }
  return flags;
}

// The worst angle between an apex corner's normal and its triangle's
// generator normal (radians), over the triangles with area.
double worst_apex_normal(const TopoDS_Face& face, const occ::handle<Poly_Triangulation>& mesh,
                         const std::vector<gp_Pnt>& apexes) {
  const occ::handle<Geom_Surface> surface = bare_surface(face);
  const std::vector<bool> apex = apex_flags(mesh, apexes);
  double worst = 0.0;
  for (int t = 1; t <= mesh->NbTriangles(); ++t) {
    if (area_of(mesh, t) <= 1e-12) {
      continue;
    }
    int corners[3] = {0, 0, 0};
    mesh->Triangle(t).Get(corners[0], corners[1], corners[2]);
    const std::optional<gp_Dir> generator = generator_normal(surface, mesh, corners, apex);
    for (const int corner : corners) {
      if (apex[static_cast<std::size_t>(corner)] && generator) {
        worst = std::max(worst, mesh->Normal(corner).Angle(*generator));
      }
    }
  }
  return worst;
}

// The view's meshing of one body: split, normals, and what stays.
void check_body(const char* what, const TopoDS_Shape& body, const std::vector<gp_Pnt>& apexes, int apex_faces) {
  const io::MeshOptions options = view_options();
  // triangulate meshes a copy and leaves its nodes as OCCT makes them: the
  // state before the split.
  const TopoDS_Shape meshed = io::triangulate(body, options);
  std::vector<ApexFace> found;
  for (const TopoDS_Face& face : faces_of(meshed)) {
    const occ::handle<Poly_Triangulation> mesh = mesh_of(face);
    CHECK(!mesh.IsNull());
    if (mesh.IsNull()) {
      continue;
    }
    const std::vector<bool> apex = apex_flags(mesh, apexes);
    if (std::find(apex.begin(), apex.end(), true) == apex.end()) {
      continue;
    }
    ApexFace one;
    one.face = face;
    one.mesh = mesh;
    one.nodes_before = mesh->NbNodes();
    one.places_before = triangle_places(mesh);
    // OCCT's normals on the mesh as it was made, the apex's included.
    const occ::handle<Poly_Triangulation> before = new Poly_Triangulation(mesh);
    before->RemoveNormals();
    BRepLib_ToolTriangulatedShape::ComputeNormals(face, before);
    for (int n = 1; n <= before->NbNodes(); ++n) {
      one.normals_before.push_back(before->Normal(n));
    }
    const std::vector<int> uses = uses_of(mesh);
    int apex_nodes = 0;
    int most = 0;
    for (int n = 1; n <= mesh->NbNodes(); ++n) {
      if (apex[static_cast<std::size_t>(n)]) {
        ++apex_nodes;
        most = std::max(most, uses[static_cast<std::size_t>(n)]);
      }
    }
    std::printf("%s: before, %d nodes at the apex, up to %d triangles each, OCCT's normals there up to %.2f "
                "degrees from the generators'\n",
                what, apex_nodes, most, worst_apex_normal(face, before, apexes) * 180.0 / kPi);
    found.push_back(one);
  }
  std::printf("%s: %zu faces with an apex\n", what, found.size());
  CHECK(static_cast<int>(found.size()) == apex_faces);

  const std::size_t added = io::split_apex_nodes(meshed);
  std::printf("%s: %zu nodes added at the apexes\n", what, added);
  CHECK(added > 0);
  CHECK(io::split_apex_nodes(meshed) == 0); // already split
  io::set_apex_normals(meshed);

  for (const ApexFace& one : found) {
    const occ::handle<Poly_Triangulation>& mesh = one.mesh;
    // The triangles and their corners as they were.
    CHECK(triangle_places(mesh) == one.places_before);
    CHECK(mesh->NbNodes() > one.nodes_before);
    CHECK(mesh->HasNormals());
    if (!mesh->HasNormals()) {
      continue;
    }
    // Every apex node a corner of one triangle with area at most.
    const std::vector<bool> apex = apex_flags(mesh, apexes);
    const std::vector<int> uses = uses_of(mesh);
    int shared = 0;
    for (int n = 1; n <= mesh->NbNodes(); ++n) {
      if (apex[static_cast<std::size_t>(n)] && uses[static_cast<std::size_t>(n)] > 1) {
        ++shared;
      }
    }
    CHECK(shared == 0);
    // Its normal the generator's at the triangle's place round the apex.
    const double worst = worst_apex_normal(one.face, mesh, apexes);
    std::printf("%s: after, apex normals up to %.5f degrees from the generators'\n", what,
                worst * 180.0 / kPi);
    CHECK(worst < kGenerator);
    // The other nodes' normals as OCCT computes them.
    double moved = 0.0;
    for (int n = 1; n <= one.nodes_before; ++n) {
      if (!apex[static_cast<std::size_t>(n)]) {
        moved = std::max(moved, mesh->Normal(n).Angle(one.normals_before[static_cast<std::size_t>(n - 1)]));
      }
    }
    CHECK(moved < 1e-6);
  }

  // mesh_in_place, as the view meshes: split as it meshes.
  const TopoDS_Shape shown = body;
  CHECK(io::mesh_in_place(shown, options));
  int shown_apex_faces = 0;
  for (const TopoDS_Face& face : faces_of(shown)) {
    const occ::handle<Poly_Triangulation> mesh = mesh_of(face);
    if (mesh.IsNull()) {
      continue;
    }
    const std::vector<bool> apex = apex_flags(mesh, apexes);
    const std::vector<int> uses = uses_of(mesh);
    bool any = false;
    for (int n = 1; n <= mesh->NbNodes(); ++n) {
      if (apex[static_cast<std::size_t>(n)]) {
        any = true;
        CHECK(uses[static_cast<std::size_t>(n)] <= 1);
      }
    }
    shown_apex_faces += any ? 1 : 0;
  }
  CHECK(shown_apex_faces == apex_faces);
  CHECK(io::split_apex_nodes(shown) == 0);

  // face_meshes: each vertex at the apex a corner of one triangle, its
  // normal along its triangle's other corners'.
  const io::FaceMeshes faces = io::face_meshes(body, options);
  const auto point = [&faces](std::uint32_t v) {
    const auto& p = faces.vertices[v];
    return gp_Pnt(p[0], p[1], p[2]);
  };
  const auto normal = [&faces](std::uint32_t v) {
    const auto& n = faces.normals[v];
    return gp_Vec(n[0], n[1], n[2]);
  };
  std::vector<int> vertex_uses(faces.vertices.size(), 0);
  double worst = 0.0;
  int apex_corners = 0;
  for (const auto& t : faces.triangles) {
    const gp_Vec facet = gp_Vec(point(t[0]), point(t[1])).Crossed(gp_Vec(point(t[0]), point(t[2])));
    if (facet.Magnitude() <= 1e-12) {
      continue;
    }
    for (int i = 0; i < 3; ++i) {
      const gp_Pnt p = point(t[i]);
      const bool at_apex =
          std::any_of(apexes.begin(), apexes.end(), [&p](const gp_Pnt& apex) { return p.Distance(apex) < 1e-6; });
      if (!at_apex) {
        continue;
      }
      ++apex_corners;
      ++vertex_uses[t[i]];
      const gp_Vec others = normal(t[(i + 1) % 3]) + normal(t[(i + 2) % 3]);
      if (others.Magnitude() > 1e-12) {
        worst = std::max(worst, normal(t[i]).Angle(others));
      }
    }
  }
  std::printf("%s: face meshes, %d apex corners, normals up to %.4f degrees from their triangles' others\n", what,
              apex_corners, worst * 180.0 / kPi);
  CHECK(apex_corners > 0);
  CHECK(*std::max_element(vertex_uses.begin(), vertex_uses.end()) <= 1);
  CHECK(worst < kFaceMeshes);
}

} // namespace

MITCAD_BUNDLED_TEST(apex_normals) {
  check_body("revolved", reported_body(), {gp_Pnt(0.0, -0.5, 0.0), gp_Pnt(0.0, 0.5, 0.0)}, 2);
  check_body("cone primitive", cone_primitive(), {gp_Pnt(0.0, 0.0, 40.0)}, 1);

  // A sphere's poles have one normal: no apex, nothing changed.
  const TopoDS_Shape sphere = io::triangulate(BRepPrimAPI_MakeSphere(20.0).Shape(), view_options());
  CHECK(io::split_apex_nodes(sphere) == 0);
  io::set_apex_normals(sphere);
  for (const TopoDS_Face& face : faces_of(sphere)) {
    const occ::handle<Poly_Triangulation> mesh = mesh_of(face);
    CHECK(!mesh.IsNull() && !mesh->HasNormals());
  }

  if (test::failures == 0) {
    std::puts("test_apex_normals: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
