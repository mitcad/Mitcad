// SPDX-License-Identifier: MIT
// How often the sections of stored designs meet a pair of faces OCCT could
// not intersect, and whether a refused one was right (mitcad#6330).
//
// A section is refused when its boolean lost the curve where the plane
// crosses a face (mitcad#6115, geometry/analysis/src/failed_pairs.cpp).
// This sections the bodies of one design by planes across their boxes, at
// two places along each axis, with the two booleans of analysis::section()
// (its curves, and the part of the plane inside the solids), and prints a
// line per section:
//
//   section b<body> <axis><place> made          no pair of faces failed
//   section b<body> <axis><place> touches       a pair failed, none crosses
//   section b<body> <axis><place> refused right|lacking|open: <measures>
//   section b<body> <axis><place> other: <why>  the boolean itself failed
//
// `right`: the booleans' result lacks nothing although the section is
// refused. The measure is independent of the booleans: the body's triangles
// cut by the same plane give the section's area and length, and the
// triangles of each face whose intersection failed the places where its
// curve has to be. `lacking`: area, length or such a curve is missing.
// `open`: the triangles cannot tell (a face without triangles, a face lying
// in the plane).
//
//   stored_sections self-test
//   stored_sections f3d <file.f3d> <bodies>       its stored bodies
//   stored_sections design <file.mitcad> <bodies> its bodies, recomputed
//
// <bodies>: at most so many of the design's bodies, spread evenly. Exits 3
// when the design cannot be opened. stored-sections-test.py runs it on the
// designs and adds up the lines.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <regex>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../../geometry/analysis/src/failed_pairs.hpp"
#include "bundled_test.hpp"
#include "mitcad/analysis/common.hpp"
#include "mitcad/analysis/section.hpp"
#include "mitcad/geometry/brep_import.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/brep_import.h"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "stored_body.hpp"

namespace {

using FaceMap = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

constexpr int kNotOpened = 3;

int failures = 0;

void check(bool ok, const char* expression, int line) {
  if (!ok) {
    std::fprintf(stderr, "test_stored_sections.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// A boolean's result and the pairs of faces it could not intersect.
struct Boolean {
  bool done = false;
  std::string why; // not done
  TopoDS_Shape shape;
  std::vector<std::pair<TopoDS_Face, TopoDS_Face>> failed;
  bool lost = false; // a failed pair crosses: the section is refused
};

Boolean built(BRepAlgoAPI_BooleanOperation& operation) {
  Boolean result;
  try {
    operation.Build();
    result.failed = mitcad::analysis::detail::failed_face_pairs(operation.GetReport());
    result.lost = mitcad::analysis::detail::crossing_lost(operation.GetReport());
    if (operation.IsDone() && !operation.HasErrors()) {
      result.done = true;
      result.shape = operation.Shape();
    } else {
      result.why = "the boolean failed";
    }
  } catch (const Standard_Failure& failure) {
    const char* message = failure.what();
    result.why = message != nullptr && *message != '\0' ? message : "the boolean failed";
  }
  return result;
}

gp_Pnt point(const mitcad::analysis::Vec3& v) { return gp_Pnt(v.x, v.y, v.z); }

// The curves of analysis::section().
Boolean curves_at(const TopoDS_Shape& shape, const gp_Pln& plane) {
  BRepAlgoAPI_Section operation(shape, plane, false);
  operation.Approximation(true);
  operation.SetNonDestructive(true);
  return built(operation);
}

// The faces of analysis::section(): what a square of the plane larger than
// the solids has in common with them.
Boolean faces_at(const TopoDS_Shape& solids, const gp_Pln& plane) {
  const mitcad::analysis::Bounds box = mitcad::analysis::bounds(solids);
  const gp_Pnt low = point(box.min);
  const gp_Pnt high = point(box.max);
  const double size = low.Distance(high) + 1.0;
  const gp_Pnt center = low.XYZ() * 0.5 + high.XYZ() * 0.5;
  const gp_Vec normal(plane.Axis().Direction());
  const double distance = gp_Vec(plane.Location(), center).Dot(normal);
  const gp_Pln here(center.Translated(normal * -distance), plane.Axis().Direction());
  const TopoDS_Face square = BRepBuilderAPI_MakeFace(here, -size, size, -size, size).Face();
  BRepAlgoAPI_Common operation;
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(square);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(solids);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  return built(operation);
}

// Where a plane cuts triangles.
struct Segment {
  gp_Pnt from;
  gp_Pnt to;
  double sine = 1.0; // of the angle between the triangle and the plane
};

struct MeshCut {
  bool whole = true; // every face has triangles
  std::vector<Segment> segments;
  double area = 0.0;   // enclosed, holes taken off
  double length = 0.0; // of the segments
  double blur = 0.0;   // what the triangles' distance from the faces makes of the area
};

// A copy of `shape` with triangles at most `deflection` from its faces; the
// shape itself stays as it is.
TopoDS_Shape triangulated(const TopoDS_Shape& shape, double deflection) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, true, false).Shape();
  const BRepMesh_IncrementalMesh mesh(copy, deflection, false, 0.2, true);
  return copy;
}

// How far a segment may lie from the curve it stands for: the triangles'
// distance from the face, more where the plane cuts the face flatly.
double reach(const Segment& segment, double deflection) {
  return 3.0 * deflection / std::max(segment.sine, 0.02) + Precision::Confusion();
}

// The triangles of `mesh` cut by the plane moved by `shift` along its
// normal. Each triangle gives a segment directed by its winding, so that
// the segments of a closed body enclose their area with one sign and its
// holes with the other.
MeshCut cut(const TopoDS_Shape& mesh, const gp_Pln& plane, double shift, double deflection) {
  MeshCut result;
  const gp_Vec normal(plane.Axis().Direction());
  const gp_Pnt origin = plane.Location().Translated(normal * shift);
  double twice = 0.0;
  for (TopExp_Explorer it(mesh, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> triangles = BRep_Tool::Triangulation(face, location);
    if (triangles.IsNull()) {
      result.whole = false;
      continue;
    }
    const gp_Trsf place = location.Transformation();
    for (int i = 1; i <= triangles->NbTriangles(); ++i) {
      int n[3] = {0, 0, 0};
      triangles->Triangle(i).Get(n[0], n[1], n[2]);
      if (face.Orientation() == TopAbs_REVERSED) {
        std::swap(n[1], n[2]);
      }
      gp_Pnt p[3];
      double height[3] = {0.0, 0.0, 0.0};
      for (int k = 0; k < 3; ++k) {
        p[k] = triangles->Node(n[k]).Transformed(place);
        height[k] = gp_Vec(origin, p[k]).Dot(normal);
      }
      Segment segment;
      int ends = 0;
      for (int k = 0; k < 3; ++k) {
        const int next = (k + 1) % 3;
        const bool above = height[k] > 0.0;
        if (above == (height[next] > 0.0)) {
          continue;
        }
        const double t = height[k] / (height[k] - height[next]);
        const gp_Pnt at = p[k].XYZ() + (p[next].XYZ() - p[k].XYZ()) * t;
        (above ? segment.from : segment.to) = at;
        ++ends;
      }
      if (ends != 2) {
        continue;
      }
      const gp_Vec across = gp_Vec(p[0], p[1]).Crossed(gp_Vec(p[0], p[2]));
      if (across.Magnitude() > 0.0) {
        segment.sine = across.Crossed(normal).Magnitude() / across.Magnitude();
      }
      const double length = segment.from.Distance(segment.to);
      twice += gp_Vec(origin, segment.from).Crossed(gp_Vec(origin, segment.to)).Dot(normal);
      result.length += length;
      result.blur += length * reach(segment, deflection);
      if (length > Precision::Confusion()) {
        result.segments.push_back(segment);
      }
    }
  }
  result.area = 0.5 * std::abs(twice);
  return result;
}

TopoDS_Compound edges_of(const TopoDS_Shape& shape) {
  TopoDS_Compound edges;
  const BRep_Builder builder;
  builder.MakeCompound(edges);
  if (!shape.IsNull()) {
    FaceMap own;
    TopExp::MapShapes(shape, TopAbs_EDGE, own);
    for (int i = 1; i <= own.Extent(); ++i) {
      builder.Add(edges, own(i));
    }
  }
  return edges;
}

double length_of(const TopoDS_Shape& shape) {
  GProp_GProps linear;
  if (!shape.IsNull()) {
    BRepGProp::LinearProperties(shape, linear);
  }
  return linear.Mass();
}

double area_of(const TopoDS_Shape& shape) {
  return shape.IsNull() || !TopExp_Explorer(shape, TopAbs_FACE).More()
             ? 0.0
             : mitcad::analysis::surface_properties(shape).Mass();
}

enum class Verdict { Right, Lacking, Open };

struct Judgement {
  Verdict verdict = Verdict::Open;
  std::string measures;
};

std::string number(double value) {
  char text[32];
  std::snprintf(text, sizeof text, "%.6g", value);
  return text;
}

// The places, of at most 200 along the curves where the plane cuts the
// failed face, that no edge of the result comes near.
int places_without_edge(const TopoDS_Face& face, const gp_Pln& plane, const TopoDS_Compound& edges, double deflection,
                        double shift, int& places, bool& whole) {
  const TopoDS_Shape mesh = triangulated(face, deflection);
  const MeshCut above = cut(mesh, plane, shift, deflection);
  const MeshCut below = cut(mesh, plane, -shift, deflection);
  whole = whole && above.whole;
  // A face that only reaches the plane is cut on one side of it.
  const MeshCut& crossing = above.length < below.length ? above : below;
  const std::size_t step = crossing.segments.size() / 200 + 1;
  const bool none = !TopExp_Explorer(edges, TopAbs_EDGE).More();
  int missing = 0;
  places = 0;
  for (std::size_t i = 0; i < crossing.segments.size(); i += step) {
    const Segment& segment = crossing.segments[i];
    const gp_Pnt middle = segment.from.XYZ() * 0.5 + segment.to.XYZ() * 0.5;
    ++places;
    if (none) {
      ++missing;
      continue;
    }
    const BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(middle).Vertex(), edges);
    if (!distance.IsDone() || distance.Value() > reach(segment, deflection) + BRep_Tool::Tolerance(face)) {
      ++missing;
    }
  }
  return missing;
}

// Whether the booleans' results are the section of `body` by the plane,
// from triangles alone. `solid`: the body has solids, so that the section
// has faces; `in_curves` and `in_faces`: the faces of the body whose
// intersection failed in each boolean.
Judgement judge(const TopoDS_Shape& body, bool solid, const gp_Pln& plane, const TopoDS_Shape& curves,
                const TopoDS_Shape& faces, const std::vector<TopoDS_Face>& in_curves,
                const std::vector<TopoDS_Face>& in_faces) {
  const mitcad::analysis::Bounds box = mitcad::analysis::bounds(body);
  const double deflection = 1e-4 * point(box.min).Distance(point(box.max));
  // Cut just above and just below the plane: the two differ where a face
  // lies in it, and one of them holds.
  constexpr double kShift = 1e-6;
  const TopoDS_Shape mesh = triangulated(body, deflection);
  const MeshCut sides[2] = {cut(mesh, plane, kShift, deflection), cut(mesh, plane, -kShift, deflection)};
  const double area = area_of(faces);
  const double length = length_of(curves);
  bool agrees = false;
  for (const MeshCut& side : sides) {
    const bool enclosed = !solid || std::abs(area - side.area) <= side.blur + 1e-6 * side.area;
    agrees = agrees || (enclosed && length >= 0.99 * side.length - deflection);
  }
  bool whole = sides[0].whole;
  int missing = 0;
  int places = 0;
  const auto look = [&](const std::vector<TopoDS_Face>& failed, const TopoDS_Shape& result) {
    const TopoDS_Compound edges = edges_of(result);
    for (const TopoDS_Face& face : failed) {
      int here = 0;
      missing += places_without_edge(face, plane, edges, deflection, kShift, here, whole);
      places += here;
    }
  };
  look(in_curves, curves);
  look(in_faces, faces);

  Judgement result;
  const bool in_plane = std::abs(sides[0].area - sides[1].area) > sides[0].blur + sides[1].blur;
  if (!whole || (!agrees && missing == 0 && in_plane)) {
    result.verdict = Verdict::Open;
  } else {
    result.verdict = agrees && missing == 0 ? Verdict::Right : Verdict::Lacking;
  }
  result.measures = "area " + number(area) + ", by triangles " + number(sides[0].area) + " above and " +
                    number(sides[1].area) + " below (within " + number(std::max(sides[0].blur, sides[1].blur)) +
                    "); length " + number(length) + ", by triangles " + number(sides[0].length) + " and " +
                    number(sides[1].length) + "; no edge at " + std::to_string(missing) + " of " +
                    std::to_string(places) + " places on the failed faces";
  return result;
}

const char* surface_kind(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face, false).GetType()) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_Cylinder:
    return "cylinder";
  case GeomAbs_Cone:
    return "cone";
  case GeomAbs_Sphere:
    return "sphere";
  case GeomAbs_Torus:
    return "torus";
  case GeomAbs_BezierSurface:
    return "Bezier";
  case GeomAbs_BSplineSurface:
    return "B-spline";
  case GeomAbs_SurfaceOfRevolution:
    return "revolution";
  case GeomAbs_SurfaceOfExtrusion:
    return "extrusion";
  case GeomAbs_OffsetSurface:
    return "offset";
  case GeomAbs_OtherSurface:
    return "other";
  }
  return "other";
}

// What a refused section's failed face is like: its surface, how far its
// own triangles reach below and above the plane, its largest tolerance.
std::string face_words(const TopoDS_Face& face, const gp_Pln& plane) {
  const mitcad::analysis::Bounds box = mitcad::analysis::bounds(face);
  const TopoDS_Shape mesh = triangulated(face, 1e-4 * point(box.min).Distance(point(box.max)) + 1e-7);
  const gp_Vec normal(plane.Axis().Direction());
  double low = 0.0;
  double high = 0.0;
  bool any = false;
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> triangles = BRep_Tool::Triangulation(TopoDS::Face(mesh), location);
  for (int i = 1; !triangles.IsNull() && i <= triangles->NbNodes(); ++i) {
    const double height =
        gp_Vec(plane.Location(), triangles->Node(i).Transformed(location.Transformation())).Dot(normal);
    low = any ? std::min(low, height) : height;
    high = any ? std::max(high, height) : height;
    any = true;
  }
  const double tolerance = std::max({BRep_Tool::Tolerance(face), BRep_Tool::MaxTolerance(face, TopAbs_EDGE),
                                     BRep_Tool::MaxTolerance(face, TopAbs_VERTEX)});
  return std::string(surface_kind(face)) + " from " + number(low) + " to " + number(high) + " of the plane, tolerance " +
         number(tolerance);
}

// The body's faces among the pairs: the other of each is the plane's.
std::vector<TopoDS_Face> body_faces(const std::vector<std::pair<TopoDS_Face, TopoDS_Face>>& pairs,
                                    const FaceMap& own) {
  std::vector<TopoDS_Face> found;
  for (const auto& [a, b] : pairs) {
    if (own.Contains(a)) {
      found.push_back(a);
    } else if (own.Contains(b)) {
      found.push_back(b);
    }
  }
  return found;
}

// Whether analysis::section() refuses the plane for a lost crossing.
bool refused_by_section(const TopoDS_Shape& shape, const gp_Pln& plane) {
  const gp_Pnt& at = plane.Location();
  const gp_Dir& along = plane.Axis().Direction();
  try {
    mitcad::analysis::section(shape, {{at.X(), at.Y(), at.Z()}, {along.X(), along.Y(), along.Z()}});
  } catch (const mitcad::analysis::Error& error) {
    return std::string(error.what()).find("could not be intersected with one of the faces") != std::string::npos;
  }
  return false;
}

// One section and its line.
void section_line(const std::string& name, const TopoDS_Shape& body, const TopoDS_Shape& solids, const gp_Pln& plane) {
  const bool solid = TopExp_Explorer(solids, TopAbs_SOLID).More();
  const Boolean curves = curves_at(body, plane);
  Boolean faces;
  faces.done = true;
  if (solid) {
    faces = faces_at(solids, plane);
  }
  const bool failed = !curves.failed.empty() || !faces.failed.empty();
  const bool lost = curves.lost || faces.lost;
  if (failed) {
    // What is counted is what the program does.
    const bool refused = refused_by_section(body, plane);
    if (refused != lost) {
      std::fprintf(stderr, "check failed: section %s: refused %d here, %d by analysis::section\n", name.c_str(),
                   lost ? 1 : 0, refused ? 1 : 0);
      ++failures;
    }
  }
  std::string line = "section " + name + " ";
  if (lost) {
    FaceMap own;
    TopExp::MapShapes(body, TopAbs_FACE, own);
    TopExp::MapShapes(solids, TopAbs_FACE, own);
    const std::vector<TopoDS_Face> in_curves = body_faces(curves.failed, own);
    const std::vector<TopoDS_Face> in_faces = body_faces(faces.failed, own);
    if (!curves.done || !faces.done) {
      line += "refused lacking: " + (curves.done ? faces.why : curves.why);
    } else if (in_curves.size() != curves.failed.size() || in_faces.size() != faces.failed.size()) {
      line += "refused open: a failed face is not the body's";
    } else {
      const Judgement judgement = judge(body, solid, plane, curves.shape, faces.shape, in_curves, in_faces);
      line += judgement.verdict == Verdict::Right     ? "refused right: "
              : judgement.verdict == Verdict::Lacking ? "refused lacking: "
                                                      : "refused open: ";
      line += judgement.measures;
      const std::vector<TopoDS_Face>& shown = in_curves.empty() ? in_faces : in_curves;
      for (std::size_t i = 0; i < shown.size() && i < 3; ++i) {
        line += "; failed face: " + face_words(shown[i], plane);
      }
    }
  } else if (!curves.done || !faces.done) {
    line += "other: " + (curves.done ? faces.why : curves.why);
  } else {
    line += failed ? "touches" : "made";
  }
  std::printf("%s\n", line.c_str());
  std::fflush(stdout);
}

bool on_surfaces(const TopoDS_Shape& shape) {
  bool any = false;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    if (BRep_Tool::Surface(TopoDS::Face(it.Current()), location).IsNull()) {
      return false;
    }
    any = true;
  }
  return any;
}

// The body's sections: across its box at its middle, where a symmetric body
// has its edges and seams, and at an uneven place, along each axis.
void section_body(const std::string& name, const TopoDS_Shape& body) {
  if (body.IsNull() || !on_surfaces(body)) {
    std::printf("body %s: no faces on surfaces\n", name.c_str());
    return;
  }
  const mitcad::analysis::Bounds box = mitcad::analysis::bounds(body);
  if (box.empty) {
    return;
  }
  const TopoDS_Shape solids = mitcad::analysis::oriented_solids(body);
  const gp_Dir axes[3] = {gp_Dir(1, 0, 0), gp_Dir(0, 1, 0), gp_Dir(0, 0, 1)};
  const char* const names[3] = {"x", "y", "z"};
  for (int axis = 0; axis < 3; ++axis) {
    for (const double place : {0.5, 0.31}) {
      const gp_Pnt at = point(box.min).XYZ() * (1.0 - place) + point(box.max).XYZ() * place;
      char label[16];
      std::snprintf(label, sizeof label, "%s%.2f", names[axis], place);
      section_line(name + " " + label, body, solids, gp_Pln(at, axes[axis]));
    }
  }
}

// At most `most` of `count` places, spread evenly.
std::vector<std::size_t> spread(std::size_t count, std::size_t most) {
  std::vector<std::size_t> places;
  const std::size_t taken = std::min(count, most);
  for (std::size_t i = 0; i < taken; ++i) {
    places.push_back(i * count / taken);
  }
  return places;
}

template <class Work>
void body_guarded(const std::string& name, Work&& work) {
  try {
    work();
  } catch (const std::exception& error) {
    std::printf("body %s: %s\n", name.c_str(), error.what());
  }
}

void f3d_bodies(const std::string& path, std::size_t most) {
  const rust::Vec<mitcad::f3d::BrepBodyData> bodies = mitcad::f3d::f3d_read_bodies(path);
  std::printf("bodies %zu\n", bodies.size());
  for (const std::size_t i : spread(bodies.size(), most)) {
    const std::string name = "b" + std::to_string(i);
    body_guarded(name, [&] {
      const auto result = mitcad::brep::build_body(mitcad::stored::to_body(bodies[i]));
      section_body(name, result.shape);
    });
  }
}

void design_bodies(const std::filesystem::path& path, std::size_t most) {
  std::ifstream in(path, std::ios::binary);
  const std::string text{std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>()};
  rust::Box<mitcad::Document> document = mitcad::load_document(text);
  document->command(R"({"cmd": "recompute"})");
  const std::string answer(document->query(R"({"query": "bodies"})"));
  static const std::regex body(R"re("uid":"(F[0-9]+\.b[0-9]+)")re");
  std::vector<std::string> uids;
  for (auto it = std::sregex_iterator(answer.begin(), answer.end(), body); it != std::sregex_iterator(); ++it) {
    const std::string uid = (*it)[1].str();
    if (std::find(uids.begin(), uids.end(), uid) == uids.end()) {
      uids.push_back(uid);
    }
  }
  std::printf("bodies %zu\n", uids.size());
  for (const std::size_t i : spread(uids.size(), most)) {
    const auto shape = document->body_shape(uids[i]);
    if (!shape) {
      continue;
    }
    const std::string name = "b" + std::to_string(i);
    body_guarded(name, [&] { section_body(name, shape->occt()); });
  }
}

// The measure itself, on a box and a ball: a whole section is right, one
// without an edge, without its faces or without anything lacks something.
void self_test() {
  const auto whole_and_lacking = [](const char* what, const TopoDS_Shape& body, const gp_Pln& plane, double area) {
    const Boolean curves = curves_at(body, plane);
    const Boolean faces = faces_at(mitcad::analysis::oriented_solids(body), plane);
    CHECK(curves.done && faces.done && !curves.lost && !faces.lost);
    CHECK(curves.failed.empty() && faces.failed.empty());
    CHECK(!refused_by_section(body, plane));
    CHECK(std::abs(area_of(faces.shape) - area) <= 1e-5 * area);
    // Every face of the body as one whose intersection failed.
    std::vector<TopoDS_Face> all;
    for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
      all.push_back(TopoDS::Face(it.Current()));
    }
    const Judgement whole = judge(body, true, plane, curves.shape, faces.shape, all, all);
    std::printf("%s: %s\n", what, whole.measures.c_str());
    CHECK(whole.verdict == Verdict::Right);
    CHECK(judge(body, true, plane, curves.shape, TopoDS_Shape(), all, {}).verdict == Verdict::Lacking);
    CHECK(judge(body, true, plane, TopoDS_Shape(), faces.shape, all, {}).verdict == Verdict::Lacking);
    // One edge short, its faces there.
    TopoDS_Compound short_of_one;
    const BRep_Builder builder;
    builder.MakeCompound(short_of_one);
    TopExp_Explorer it(curves.shape, TopAbs_EDGE);
    CHECK(it.More());
    for (it.Next(); it.More(); it.Next()) {
      builder.Add(short_of_one, it.Current());
    }
    CHECK(judge(body, true, plane, short_of_one, faces.shape, all, {}).verdict == Verdict::Lacking);
  };
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 10.0, 20.0, 30.0).Shape();
  whole_and_lacking("a box", box, gp_Pln(gp_Pnt(0, 0, 10), gp_Dir(0, 0, 1)), 200.0);
  const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(gp_Pnt(1, 2, 3), 5.0).Shape();
  whole_and_lacking("a ball", ball, gp_Pln(gp_Pnt(0, 0, 6), gp_Dir(0, 0, 1)), 16.0 * std::acos(-1.0));
  section_body("box", box);
  CHECK(spread(3, 6) == (std::vector<std::size_t>{0, 1, 2}));
  CHECK(spread(12, 4) == (std::vector<std::size_t>{0, 3, 6, 9}));
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(stored_sections) {
  const std::string kind = argc > 1 ? argv[1] : "";
  if (kind != "self-test" && !((kind == "f3d" || kind == "design") && argc == 4)) {
    std::fprintf(stderr, "usage: stored_sections self-test | f3d <file> <bodies> | design <file> <bodies>\n");
    return 2;
  }
  try {
    if (kind == "self-test") {
      self_test();
    } else {
      const std::size_t most = static_cast<std::size_t>(std::max(1, std::atoi(argv[3])));
      if (kind == "f3d") {
        f3d_bodies(argv[2], most);
      } else {
        design_bodies(argv[2], most);
      }
    }
  } catch (const rust::Error& error) {
    std::printf("not opened: %s\n", error.what());
    return kNotOpened;
  } catch (const std::exception& error) {
    std::fprintf(stderr, "stored_sections: %s\n", error.what());
    return 2;
  }
  return failures == 0 ? 0 : 1;
}
