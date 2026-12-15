// SPDX-License-Identifier: MIT
// A modelled straight thread on a face within micrometres of its crest
// (mitcad#4529). A blind bore rounded to the micrometre, as the fit to the
// thread writes it (66.376 mm for an M68x1.5 whose minor diameter is
// 66.3762), lay a tenth of a micrometre inside the crest: the thread cut
// that ring away, and at the bore's flat floor the faces it left beside the
// grooves' end could not be triangulated (the mesh export of the body
// failed or ran for minutes). A face that close on the material's side of
// the crest is now the crest: its pieces stay between the grooves.
//
// `offsets`: M68x1.5 in a Ø88 x 17.5 stock with a blind bore 7.5 deep,
// the bore's radius 0.0001 to 0.005 mm inside the crest (and 0.0001 at
// the thread angles 90 and 180 degrees), M42x1.5 and M60x1.5 at 0.0001:
// the body is valid, keeps pieces of the bore between the grooves, holds
// the exact crest's material and at most the ring more, and every face is
// triangulated as the mesh export (STL, 3MF, OBJ) does it, closed.
// `controls`: the exact crest, bores 0.0001 and 0.001 wider than it (the
// thread fills the band), 0.01 inside it (cut: no piece of the bore
// stays), M20x2.5 and M30x1.5, a through bore, a blind bore with a
// relief groove at its floor, an external thread on a shaft 0.0001 over
// its major diameter against a shoulder, and a fine pitch (0.2) whose
// grooves reach only 0.01 past the crest: there 0.004 counts as on the
// crest and 0.0055 not (half the grooves' reach). All mesh closed (the
// 0.01 cut since mitcad#4599).
// `shell`: the shell of a rod 0.0002 over an M1x0.25 thread's major
// diameter follows the thread with the face as its crest.
// `beyond` (mitcad#4599): faces 0.007 to 0.1 mm beyond the crest, cut to
// it, in blind and through bores and on shafts at a shoulder and free:
// every mesh closed, the floor and the shoulder one face each.

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <exception>
#include <map>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Pln.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/thread.hpp"
#include "mitcad/io/mesh.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kH = 0.8660254037844386; // H / P

struct Diameters {
  double major;
  double minor;
  double pitch;
};

// The basic profile of a size (ISO 68-1), the diameters of class 6H's
// crest (its tolerance starts at the basic size).
Diameters basic(double d, double pitch) { return {d, d - 1.25 * kH * pitch, d - 0.75 * kH * pitch}; }

ThreadSpec spec_of(const std::string& face, double pitch, const Diameters& d, double angle = 0.0) {
  ThreadSpec spec;
  spec.feature = "T";
  spec.faces = {face};
  spec.pitch = pitch;
  spec.major = d.major;
  spec.minor = d.minor;
  spec.pitch_diameter = d.pitch;
  spec.angle = angle;
  return spec;
}

ShapePtr cylinder(const std::string& feature, double radius, double z0, double z1) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = gp_Pnt(0.0, 0.0, z0);
  spec.a = radius;
  spec.c = z1 - z0;
  return primitive(spec);
}

ShapePtr cut(const ShapePtr& body, const ShapePtr& tool) {
  const BooleanResult result = boolean(BooleanOp::Cut, {body.get()}, *tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.empty() ? nullptr : result.pieces.front().shape;
}

// A Ø`stock` stock 17.5 high with a bore of radius `bore` from its bottom
// (z = 0) up to `depth` (its flat floor; through with a depth past the
// top): the bore's face is F2:side0. With a relief, a groove `relief`
// wider in radius and 2 long at the floor.
ShapePtr bored(double stock, double bore, double depth, double relief = 0.0) {
  ShapePtr body = cut(cylinder("F1", stock / 2.0, 0.0, 17.5), cylinder("F2", bore, -1.0, depth));
  if (body && relief > 0.0) {
    body = cut(body, cylinder("F3", bore + relief, depth - 2.0, depth));
  }
  return body;
}

// The number of the mesh's edges that do not bound exactly two of its
// triangles; the first few printed (how many triangles use each, its ends'
// radius and height, the faces of the triangles beside it), so that a run
// shows where the mesh is open.
std::size_t open_edges(const char* what, const Shape& shape, const mitcad::io::IndexedMesh& mesh) {
  std::map<std::pair<std::uint32_t, std::uint32_t>, std::vector<std::size_t>> uses;
  for (std::size_t t = 0; t < mesh.triangles.size(); ++t) {
    const auto& triangle = mesh.triangles[t];
    for (std::size_t k = 0; k < 3; ++k) {
      const std::uint32_t a = triangle[k];
      const std::uint32_t b = triangle[(k + 1) % 3];
      uses[a < b ? std::make_pair(a, b) : std::make_pair(b, a)].push_back(t);
    }
  }
  std::size_t open = 0;
  for (const auto& use : uses) {
    if (use.second.size() == 2) {
      continue;
    }
    if (++open > 12) {
      continue;
    }
    const auto& p = mesh.vertices[use.first.first];
    const auto& q = mesh.vertices[use.first.second];
    std::fprintf(stderr, "%s: open edge used %zu times, from r %.7f z %.7f to r %.7f z %.7f, faces", what,
                 use.second.size(), std::hypot(p[0], p[1]), p[2], std::hypot(q[0], q[1]), q[2]);
    for (const std::size_t t : use.second) {
      const std::uint32_t face = t < mesh.faces.size() ? mesh.faces[t] : 0U;
      const auto& names = shape.face_names(static_cast<int>(face));
      std::fprintf(stderr, " %u (%s)", face, names.empty() ? "unnamed" : names.front().c_str());
    }
    std::fprintf(stderr, "\n");
  }
  return open;
}

double face_area(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// Where an open mesh comes from (mitcad#4599): the edges of the body
// triangulated as the mesh export does it whose polygons on the faces
// beside them differ (missing, other node counts, other nodes), and the
// small faces (under 0.05 mm2): their names, surfaces, areas and
// triangles. The first few of each are printed.
void explain_open_mesh(const char* what, const Shape& shape) {
  const TopoDS_Shape meshed = mitcad::io::triangulate(shape.occt(), mitcad::io::MeshOptions{});
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(meshed, TopAbs_FACE, faces);
  const auto describe = [&](const TopoDS_Face& face) {
    const int index = faces.FindIndex(face) - 1;
    const NameList names = index >= 0 ? shape.face_names(index) : NameList{};
    std::string text = std::to_string(index) + " (" + (names.empty() ? "unnamed" : names.front()) + ", " +
                       mitcad::io::surface_name(BRepAdaptor_Surface(face, false).GetType());
    char area[64];
    std::snprintf(area, sizeof(area), ", %.6f mm2)", face_area(face));
    return text + area;
  };
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(meshed, TopAbs_EDGE, TopAbs_FACE, faces_of);
  int printed = 0;
  for (int e = 1; e <= faces_of.Extent() && printed < 12; ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces_of.FindKey(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    std::vector<std::vector<gp_Pnt>> polygons;
    std::string beside;
    bool missing = false;
    for (const TopoDS_Shape& f : faces_of.FindFromIndex(e)) {
      const TopoDS_Face& face = TopoDS::Face(f);
      TopLoc_Location location;
      const occ::handle<Poly_Triangulation> triangulation = BRep_Tool::Triangulation(face, location);
      beside += " " + describe(face);
      if (triangulation.IsNull()) {
        missing = true;
        continue;
      }
      const occ::handle<Poly_PolygonOnTriangulation> polygon =
          BRep_Tool::PolygonOnTriangulation(edge, triangulation, location);
      if (polygon.IsNull()) {
        missing = true;
        continue;
      }
      std::vector<gp_Pnt> points;
      for (int i = 1; i <= polygon->NbNodes(); ++i) {
        points.push_back(triangulation->Node(polygon->Node(i)).Transformed(location.Transformation()));
      }
      polygons.push_back(std::move(points));
    }
    bool differ = missing;
    for (std::size_t k = 1; k < polygons.size() && !differ; ++k) {
      differ = polygons[k].size() != polygons[0].size();
      for (std::size_t i = 0; i < polygons[0].size() && !differ; ++i) {
        // (Either way round.)
        const gp_Pnt& p = polygons[0][i];
        differ = p.Distance(polygons[k][i]) > 1e-6 && p.Distance(polygons[k][polygons[0].size() - 1 - i]) > 1e-6;
      }
    }
    if (!differ) {
      continue;
    }
    ++printed;
    TopoDS_Vertex v1;
    TopoDS_Vertex v2;
    TopExp::Vertices(edge, v1, v2);
    const gp_Pnt p = BRep_Tool::Pnt(v1);
    const gp_Pnt q = BRep_Tool::Pnt(v2);
    std::string counts;
    for (const auto& polygon : polygons) {
      counts += " " + std::to_string(polygon.size());
    }
    std::fprintf(stderr,
                 "%s: edge %d from r %.7f z %.7f to r %.7f z %.7f (tolerance %.2e): polygons%s%s, nodes%s, faces%s\n",
                 what, e, std::hypot(p.X(), p.Y()), p.Z(), std::hypot(q.X(), q.Y()), q.Z(), BRep_Tool::Tolerance(edge),
                 missing ? " missing" : "", polygons.size() > 1 ? " differ" : "", counts.c_str(), beside.c_str());
  }
  printed = 0;
  for (int i = 1; i <= faces.Extent() && printed < 12; ++i) {
    const TopoDS_Face& face = TopoDS::Face(faces.FindKey(i));
    if (face_area(face) >= 0.05) {
      continue;
    }
    ++printed;
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> triangulation = BRep_Tool::Triangulation(face, location);
    int edges = 0;
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      ++edges;
    }
    std::fprintf(stderr, "%s: small face %s, %d edges, %d triangles\n", what, describe(face).c_str(), edges,
                 triangulation.IsNull() ? -1 : triangulation->NbTriangles());
  }
}

// The checks every threaded body gets: valid, and triangulated as the mesh
// export does it (the Medium tolerance, mitcad::io::MeshOptions' defaults),
// every face with triangles, and (with `closed`) the mesh closed.
void check_meshes(const char* what, const ShapePtr& threaded, bool closed = true) {
  CHECK(threaded != nullptr);
  if (!threaded) {
    return;
  }
  CHECK(BRepCheck_Analyzer(threaded->occt()).IsValid());
  try {
    const mitcad::io::IndexedMesh mesh = mitcad::io::indexed_mesh(threaded->occt(), mitcad::io::MeshOptions{});
    const std::size_t open = open_edges(what, *threaded, mesh);
    if (open > 0) {
      std::fprintf(stderr, "%s: the mesh has %zu open edges%s\n", what, open,
                   closed ? "" : " (not checked)");
      explain_open_mesh(what, *threaded);
    }
    CHECK(!mesh.triangles.empty());
    CHECK(!closed || open == 0);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the mesh failed: %s\n", what, error.what());
    CHECK(false);
  }
}

// The body threaded, or null with the error printed.
ShapePtr threaded_or_null(const char* what, const ShapePtr& body, const ThreadSpec& spec) {
  CHECK(body != nullptr);
  if (!body) {
    return nullptr;
  }
  try {
    return modeled_thread(*body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the thread failed: %s\n", what, error.what());
    CHECK(false);
    return nullptr;
  }
}

bool keeps_face(const ShapePtr& threaded, const std::string& face) {
  return threaded && !threaded->find_faces(face).empty();
}

// M68x1.5 in the stock's blind bore 7.5 deep, the bore's radius `inside`
// inside the crest, at the thread angle `angle`.
ShapePtr m68_blind(const char* what, double inside, double angle = 0.0) {
  const Diameters d = basic(68.0, 1.5);
  return threaded_or_null(what, bored(88.0, d.minor / 2.0 - inside, 7.5), spec_of("F2:side0", 1.5, d, angle));
}

void test_bores_just_inside_the_crest() {
  const Diameters d = basic(68.0, 1.5);
  const ShapePtr exact = m68_blind("M68x1.5 at the crest", 0.0);
  check_meshes("M68x1.5 at the crest", exact);
  CHECK(keeps_face(exact, "F2:side0"));
  const double exact_volume = exact ? volume(*exact) : 0.0;
  for (const double inside : {0.0001, 0.0003, 0.001, 0.002, 0.003, 0.005}) {
    const std::string what = "M68x1.5, the bore " + std::to_string(inside) + " mm inside the crest";
    const ShapePtr threaded = m68_blind(what.c_str(), inside);
    check_meshes(what.c_str(), threaded);
    // The bore is the crest: its pieces stay between the grooves.
    CHECK(keeps_face(threaded, "F2:side0"));
    if (threaded && exact) {
      // The exact crest's material and at most the ring between the bore
      // and the crest more (the crests' share of it).
      const double ring = 2.0 * kPi * (d.minor / 2.0) * inside * 7.5;
      const double slack = 2e-5 * exact_volume;
      const double v = volume(*threaded);
      if (!(v >= exact_volume - slack && v <= exact_volume + ring + slack)) {
        std::fprintf(stderr, "%s: volume %.6f, the exact crest's %.6f, the ring %.6f\n", what.c_str(), v,
                     exact_volume, ring);
      }
      CHECK(v >= exact_volume - slack && v <= exact_volume + ring + slack);
    }
  }
}

void test_thread_angles() {
  for (const double degrees : {90.0, 180.0}) {
    const std::string what = "M68x1.5 at " + std::to_string(degrees) + " degrees, the bore 0.0001 mm inside";
    const ShapePtr threaded = m68_blind(what.c_str(), 0.0001, degrees * kPi / 180.0);
    check_meshes(what.c_str(), threaded);
    CHECK(keeps_face(threaded, "F2:side0"));
  }
}

void check_size(double size, double pitch, double stock, double inside) {
  const Diameters d = basic(size, pitch);
  const std::string what = "M" + std::to_string(size) + "x" + std::to_string(pitch) + ", the bore " +
                           std::to_string(inside) + " mm inside";
  const ShapePtr threaded =
      threaded_or_null(what.c_str(), bored(stock, d.minor / 2.0 - inside, 7.5), spec_of("F2:side0", pitch, d));
  check_meshes(what.c_str(), threaded);
  CHECK(keeps_face(threaded, "F2:side0"));
}

void test_other_sizes() {
  check_size(42.0, 1.5, 60.0, 0.0001);
  check_size(60.0, 1.5, 80.0, 0.0001);
}

void test_controls() {
  const Diameters d = basic(68.0, 1.5);
  // Wider than the crest: the thread fills the band between them.
  for (const double outside : {0.0001, 0.001}) {
    const std::string what = "M68x1.5, the bore " + std::to_string(outside) + " mm outside the crest";
    check_meshes(what.c_str(), m68_blind(what.c_str(), -outside));
  }
  // Outside the near-crest tolerance: what lies beyond the crest is cut,
  // no piece of the bore stays along the thread, and the mesh is closed:
  // the ring 0.01 thin the cut leaves on the floor is one face with the
  // floor (mitcad#4599; it left 7 open edges).
  const ShapePtr far_inside = m68_blind("M68x1.5, the bore 0.01 mm inside", 0.01);
  check_meshes("M68x1.5, the bore 0.01 mm inside", far_inside);
  CHECK(far_inside && !keeps_face(far_inside, "F2:side0"));
  // The sizes that exported before.
  check_size(20.0, 2.5, 30.0, 0.0001);
  check_size(30.0, 1.5, 40.0, 0.0001);
  // A through bore, and a blind one with a relief groove at its floor.
  const ShapePtr through = threaded_or_null("M68x1.5 through", bored(88.0, d.minor / 2.0 - 0.0001, 18.5),
                                            spec_of("F2:side0", 1.5, d));
  check_meshes("M68x1.5 through", through);
  CHECK(keeps_face(through, "F2:side0"));
  const ShapePtr relieved = threaded_or_null("M68x1.5 relieved", bored(88.0, d.minor / 2.0 - 0.0001, 7.5, 0.9),
                                             spec_of("F2:side0", 1.5, d));
  check_meshes("M68x1.5 relieved", relieved);
  CHECK(keeps_face(relieved, "F2:side0"));
}

void test_external_at_a_shoulder() {
  // A shaft 0.0001 in radius over M68's major diameter, 10 long on a Ø80
  // shoulder 5 thick.
  const Diameters d = basic(68.0, 1.5);
  const ShapePtr shoulder = cylinder("F1", 40.0, 0.0, 5.0);
  const ShapePtr shaft = cylinder("F2", d.major / 2.0 + 0.0001, 0.0, 15.0);
  const BooleanResult joined = boolean(BooleanOp::Join, {shoulder.get()}, *shaft);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.empty()) {
    return;
  }
  const ShapePtr threaded = threaded_or_null("M68x1.5 at a shoulder", joined.pieces.front().shape,
                                             spec_of("F2:side0", 1.5, d));
  check_meshes("M68x1.5 at a shoulder", threaded);
  CHECK(keeps_face(threaded, "F2:side0"));
}

void test_fine_pitch() {
  // The grooves of a 0.2 pitch reach 0.01 past the crest: a bore 0.004
  // inside it is the crest, one 0.0055 inside is cut to it (half the
  // grooves' reach is the limit there). Through a plate 2 thick.
  const Diameters d = basic(10.0, 0.2);
  const ShapePtr near_crest = threaded_or_null(
      "fine pitch, 0.004 inside", cut(cylinder("F1", 10.0, 0.0, 2.0), cylinder("F2", d.minor / 2.0 - 0.004, -1.0, 3.0)),
      spec_of("F2:side0", 0.2, d));
  check_meshes("fine pitch, 0.004 inside", near_crest);
  CHECK(keeps_face(near_crest, "F2:side0"));
  const ShapePtr cut_crest = threaded_or_null(
      "fine pitch, 0.0055 inside", cut(cylinder("F1", 10.0, 0.0, 2.0), cylinder("F2", d.minor / 2.0 - 0.0055, -1.0, 3.0)),
      spec_of("F2:side0", 0.2, d));
  check_meshes("fine pitch, 0.0055 inside", cut_crest);
  CHECK(cut_crest && !keeps_face(cut_crest, "F2:side0"));
}

// The faces of `shape` on the plane square to Z at the height `z`, and
// how many of them hold a name of the thread T.
std::pair<int, int> faces_at_height(const ShapePtr& shape, double z) {
  int faces = 0;
  int thread = 0;
  for (int i = 0; shape && i < shape->face_count(); ++i) {
    const BRepAdaptor_Surface surface(shape->face(i), false);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (!plane.Axis().Direction().IsParallel(gp::DZ(), 1e-9) || std::abs(plane.Location().Z() - z) > 1e-6) {
      continue;
    }
    ++faces;
    for (const std::string& name : shape->face_names(i)) {
      if (name.rfind("T:", 0) == 0) {
        ++thread;
        break;
      }
    }
  }
  return {faces, thread};
}

// The faces beyond the near-crest tolerance (mitcad#4599): M68x1.5 with
// the face 0.007 to 0.1 mm on the material's side of its crest, in the
// stock's blind bore 7.5 deep and through it, and on a shaft against a
// Ø80 shoulder and a free one. What lies beyond the crest is cut (no piece
// of the face stays along the thread) and the body meshes closed: at the
// blind bore's floor and the shoulder, the ring the cut leaves (as thin as
// the face lay beyond the crest) and the grooves' ends are one face with
// the floor or the shoulder, named as the body's face. (Before, the ring
// 0.007 and 0.01 thin left the mesh open or a face untriangulated.)
void test_beyond_the_tolerance() {
  const Diameters d = basic(68.0, 1.5);
  for (const double into : {0.007, 0.01, 0.02, 0.05, 0.1}) {
    const std::string at = " " + std::to_string(into) + " mm beyond the crest";
    const std::string blind = "M68x1.5 blind" + at;
    const ShapePtr blind_body = m68_blind(blind.c_str(), into);
    check_meshes(blind.c_str(), blind_body);
    CHECK(blind_body && !keeps_face(blind_body, "F2:side0"));
    const std::pair<int, int> floor = faces_at_height(blind_body, 7.5);
    if (floor.first != 1 || floor.second != 0) {
      std::fprintf(stderr, "%s: %d faces on the floor, %d of them the thread's\n", blind.c_str(), floor.first,
                   floor.second);
    }
    CHECK(floor.first == 1 && floor.second == 0);
    const std::string through = "M68x1.5 through" + at;
    const ShapePtr through_body = threaded_or_null(through.c_str(), bored(88.0, d.minor / 2.0 - into, 18.5),
                                                   spec_of("F2:side0", 1.5, d));
    check_meshes(through.c_str(), through_body);
    CHECK(through_body && !keeps_face(through_body, "F2:side0"));
    const std::string shoulder = "M68x1.5 at a shoulder" + at;
    const BooleanResult joined = boolean(BooleanOp::Join, {cylinder("F1", 40.0, 0.0, 5.0).get()},
                                         *cylinder("F2", d.major / 2.0 + into, 0.0, 15.0));
    CHECK(joined.pieces.size() == 1);
    if (!joined.pieces.empty()) {
      const ShapePtr shouldered =
          threaded_or_null(shoulder.c_str(), joined.pieces.front().shape, spec_of("F2:side0", 1.5, d));
      check_meshes(shoulder.c_str(), shouldered);
      CHECK(shouldered && !keeps_face(shouldered, "F2:side0"));
      const std::pair<int, int> top = faces_at_height(shouldered, 5.0);
      if (top.first != 1 || top.second != 0) {
        std::fprintf(stderr, "%s: %d faces on the shoulder, %d of them the thread's\n", shoulder.c_str(),
                     top.first, top.second);
      }
      CHECK(top.first == 1 && top.second == 0);
    }
    const std::string free_shaft = "M68x1.5 free shaft" + at;
    const ShapePtr free_body = threaded_or_null(free_shaft.c_str(), cylinder("F1", d.major / 2.0 + into, 0.0, 10.0),
                                                spec_of("F1:side0", 1.5, d));
    check_meshes(free_shaft.c_str(), free_body);
    CHECK(free_body && !keeps_face(free_body, "F1:side0"));
  }
  // (Probe, not checked: a thread 10 long from 4 up a through bore 0.01
  // beyond its crest ends inside the bore, the cut's end a step as thin
  // as the face lies beyond the crest, on no face of the body.)
  ThreadSpec partial = spec_of("F2:side0", 1.5, d);
  partial.full_length = false;
  partial.length = 10.0;
  partial.offset = 4.0;
  const ShapePtr stepped =
      threaded_or_null("M68x1.5 partial, 0.01 beyond", bored(88.0, d.minor / 2.0 - 0.01, 18.5), partial);
  check_meshes("M68x1.5 partial, 0.01 beyond", stepped, false);
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

void test_shell_of_a_rod_just_over_the_crest() {
  // M1x0.25 (the basic profile) on a rod 0.0002 over its major radius, 2
  // long, shelled 0.1 inside as geometry.threaded_shell's rod: the face is
  // the crest, and the void is that rod's (the crests' offsets lie past
  // the ridge where the flanks' offsets meet, so they do not shape it).
  const double h = std::sqrt(3.0) / 2.0 * 0.25;
  const Diameters d{1.0, 1.0 - 1.25 * h, 1.0 - 0.75 * h};
  const ShapePtr plain = cylinder("F1", 0.5002, 0.0, 2.0);
  const ThreadSpec spec = spec_of("F1:side0", 0.25, d);
  try {
    const ShapePtr threaded = modeled_thread(*plain, spec);
    CHECK(keeps_face(threaded, "F1:side0"));
    ShellSpec shell_spec;
    shell_spec.inside = 0.1;
    const ShapePtr hollow_plain = shell("S", *plain, shell_spec);
    const ShapePtr result = threaded_shell("S", *threaded, *plain, *hollow_plain, spec, 0.1);
    CHECK(result != nullptr);
    if (!result) {
      return;
    }
    CHECK(count_of(result->occt(), TopAbs_SOLID) == 1);
    CHECK(count_of(result->occt(), TopAbs_SHELL) == 2);
    CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
    const double cavity = volume_of(threaded->occt()) - volume_of(result->occt());
    const double expected = 0.235593063976 * 1.8;
    if (std::abs(cavity - expected) >= 1e-4) {
      std::fprintf(stderr, "the shell's void %.9f mm3, expected %.9f\n", cavity, expected);
    }
    CHECK(std::abs(cavity - expected) < 1e-4);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell failed: %s\n", error.what());
    CHECK(false);
  }
}

} // namespace
} // namespace test

// The group to run is the first argument: offsets, controls, shell or beyond (all
// four without one).
MITCAD_BUNDLED_TEST_ARGS(thread_near_crest) {
  const char* group = argc > 1 ? argv[1] : "";
  const auto runs = [&](const char* name) { return group[0] == '\0' || std::strcmp(group, name) == 0; };
  if (runs("offsets")) {
    test::guarded("bores_just_inside_the_crest", test::test_bores_just_inside_the_crest);
    test::guarded("thread_angles", test::test_thread_angles);
    test::guarded("other_sizes", test::test_other_sizes);
  }
  if (runs("controls")) {
    test::guarded("controls", test::test_controls);
    test::guarded("external_at_a_shoulder", test::test_external_at_a_shoulder);
    test::guarded("fine_pitch", test::test_fine_pitch);
  }
  if (runs("shell")) {
    test::guarded("shell_of_a_rod_just_over_the_crest", test::test_shell_of_a_rod_just_over_the_crest);
  }
  if (runs("beyond")) {
    test::guarded("beyond_the_tolerance", test::test_beyond_the_tolerance);
  }
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("threads on faces near their crests: ok\n");
  return 0;
}
