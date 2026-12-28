// SPDX-License-Identifier: MIT
// The openings of four raised letters "o", meshed as the 3D view meshes them
// (mitcad#7291, MitCad Cloud report #2577).
//
// The reported file (`cloud-2577/` under MITCAD_MITCAD_REPORTED, a STEP file
// found by its content id, never committed) holds the letters alone, four
// solids of six faces in the places they have in a machine of about 43 000
// faces; that machine is the reporter's customer's. In the machine one
// letter's opening was half filled. Alone they were right, as the export
// wrote each edge's parameter curves anew, ending in one point; the
// machine's own file gives curves in space, and the reader's projections of
// them end some 1e-9 mm apart. Port patch 1804 took the polygons' crossing
// there for a cusp's and left one side of the opening two points. So the
// letters are read here as they are (the reporter's control) and with every
// edge given by its curve in space alone, each time:
//  - alone, and in an assembly written as a STEP file with 168 prisms of 256
//    faces, 43 032 faces in all, the prisms small enough to be meshed
//    together with the letters (one deviation), the letters first and last;
//  - meshed as a job meshes every body of a design (io::mesh_all_in_place,
//    the view's final tier), once more after that (every triangulation
//    kept), and as copies of the letters are meshed after a command: given
//    the triangulations of the originals first
//    (io::reuse_triangulations), then meshed.
// Checked on the eight faces with an opening: both halves of the opening
// free of triangles, the letter covered beside both, the triangles' area the
// face's, both sides of both loops cut along their curves (no chord).
// Skipped without the variable or the file.
//
// test_app_view view_letter_openings_reported <work folder>: the STEP files
// made from the reported one are written there.

#include "view/ViewTessellation.hpp"
#include "mitcad/io/body.hpp"
#include "mitcad/io/mesh.hpp"
#include "mitcad/io/step.hpp"

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <map>
#include <string>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QCryptographicHash>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Message_ProgressRange.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <gp_XY.hxx>

#include "bundled_test.hpp"

namespace {

int failures = 0;
void check(bool condition, const char* expression, int line, const std::string& what) {
  if (!condition) {
    std::fprintf(stderr, "view_letter_openings_reported.cpp:%d: %s (%s)\n", line, expression, what.c_str());
    ++failures;
  }
}
#define CHECK(expr, what) check((expr), #expr, __LINE__, (what))

// The reporter's file: the first 8 hex digits of its SHA-256.
constexpr const char* kContentId = "e14f8130";
constexpr double kPi = 3.14159265358979323846;

std::string env(const char* name) {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  std::string out;
  if (_dupenv_s(&value, &length, name) == 0 && value != nullptr) {
    out = value;
    std::free(value);
  }
  return out;
#else
  const char* value = std::getenv(name);
  return value == nullptr ? std::string() : std::string(value);
#endif
}

std::string bytes_of(const std::filesystem::path& path) {
  std::ifstream in(path, std::ios::binary);
  return std::string((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
}

// The reported file's text; empty when it is not there.
std::string reported_text() {
  const std::string reported = env("MITCAD_MITCAD_REPORTED");
  if (reported.empty()) {
    return {};
  }
  std::error_code error;
  const std::filesystem::path folder = std::filesystem::path(reported) / "cloud-2577";
  if (!std::filesystem::is_directory(folder, error)) {
    return {};
  }
  for (const auto& entry : std::filesystem::directory_iterator(folder, error)) {
    if (!entry.is_regular_file() || entry.path().extension() != ".step") {
      continue;
    }
    const std::string text = bytes_of(entry.path());
    const QByteArray hash =
        QCryptographicHash::hash(QByteArray(text.data(), static_cast<int>(text.size())), QCryptographicHash::Sha256)
            .toHex();
    if (hash.startsWith(kContentId)) {
      return text;
    }
  }
  return {};
}

void write_text(const std::string& path, const std::string& text) {
  std::ofstream out(path, std::ios::binary);
  out.write(text.data(), static_cast<std::streamsize>(text.size()));
}

// The entities ("#12") a STEP statement names, each its place and length in
// the text, its own number the first.
std::vector<std::pair<std::size_t, std::size_t>> references(const std::string& text, std::size_t from,
                                                            std::size_t to) {
  std::vector<std::pair<std::size_t, std::size_t>> found;
  for (std::size_t at = text.find('#', from); at != std::string::npos && at < to; at = text.find('#', at + 1)) {
    std::size_t end = at + 1;
    while (end < to && text[end] >= '0' && text[end] <= '9') {
      ++end;
    }
    found.emplace_back(at, end - at);
  }
  return found;
}

// A STEP text whose edges name their curves in space themselves in place of
// the SURFACE_CURVE that gives their parameter curves too: the reader then
// projects them onto the faces, as it does for a file without any.
// `replaced`: how many edges.
std::string without_parameter_curves(const std::string& text, int& replaced) {
  std::map<std::string, std::string> in_space;
  struct Edge {
    std::size_t at;
    std::size_t length;
    std::string curve;
  };
  std::vector<Edge> edges;
  std::size_t from = 0;
  for (std::size_t to = text.find(';'); to != std::string::npos; from = to + 1, to = text.find(';', from)) {
    const std::size_t equals = text.find('=', from);
    if (equals == std::string::npos || equals > to) {
      continue;
    }
    const std::size_t kind = text.find_first_not_of(" \r\n", equals + 1);
    const bool surface = text.compare(kind, 14, "SURFACE_CURVE(") == 0;
    const bool edge = text.compare(kind, 11, "EDGE_CURVE(") == 0;
    if (!surface && !edge) {
      continue;
    }
    const auto names = references(text, from, to);
    if (surface && names.size() >= 2) {
      in_space[text.substr(names[0].first, names[0].second)] = text.substr(names[1].first, names[1].second);
    } else if (edge && names.size() == 4) {
      edges.push_back({names[3].first, names[3].second, text.substr(names[3].first, names[3].second)});
    }
  }
  std::string out;
  out.reserve(text.size());
  std::size_t copied = 0;
  replaced = 0;
  for (const Edge& edge : edges) {
    const auto found = in_space.find(edge.curve);
    if (found == in_space.end()) {
      continue;
    }
    out.append(text, copied, edge.at - copied);
    out += found->second;
    copied = edge.at + edge.length;
    ++replaced;
  }
  out.append(text, copied, std::string::npos);
  return out;
}

int faces_of(const TopoDS_Shape& shape) {
  int faces = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    ++faces;
  }
  return faces;
}

// Eight prisms of 254 sides, 6 mm across, each in 21 places far from the
// letters: 168 bodies of 256 faces.
std::vector<mitcad::io::Body> prisms() {
  constexpr int kSides = 254;
  std::vector<mitcad::io::Body> bodies;
  for (int kind = 0; kind < 8; ++kind) {
    BRepBuilderAPI_MakePolygon polygon;
    for (int i = 0; i < kSides; ++i) {
      const double angle = 2.0 * kPi * i / kSides;
      polygon.Add(gp_Pnt(3.0 * std::cos(angle), 3.0 * std::sin(angle), 0.0));
    }
    polygon.Close();
    const TopoDS_Face base = BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face();
    mitcad::io::Body body;
    body.name = "Prism " + std::to_string(kind + 1);
    body.shape = BRepPrimAPI_MakePrism(base, gp_Vec(0.0, 0.0, 1.0 + 0.1 * kind)).Shape();
    for (int i = 0; i < 21; ++i) {
      mitcad::io::Placement placement;
      placement.translation = {1000.0 + 10.0 * i, 10.0 * kind, 0.0};
      body.placements.push_back(placement);
    }
    bodies.push_back(body);
  }
  return bodies;
}

double cross(const gp_XY& a, const gp_XY& b, const gp_XY& p) { return (b - a) ^ (p - a); }

// Whether a triangle covers a point of the face's parameters.
bool covered(const Poly_Triangulation& triangulation, const gp_XY& p) {
  for (int t = 1; t <= triangulation.NbTriangles(); ++t) {
    int a = 0;
    int b = 0;
    int c = 0;
    triangulation.Triangle(t).Get(a, b, c);
    const gp_XY pa = triangulation.UVNode(a).XY();
    const gp_XY pb = triangulation.UVNode(b).XY();
    const gp_XY pc = triangulation.UVNode(c).XY();
    const double ab = cross(pa, pb, p);
    const double bc = cross(pb, pc, p);
    const double ca = cross(pc, pa, p);
    if ((ab >= 0.0 && bc >= 0.0 && ca >= 0.0) || (ab <= 0.0 && bc <= 0.0 && ca <= 0.0)) {
      return true;
    }
  }
  return false;
}

double triangles_area(const Poly_Triangulation& triangulation) {
  double twice = 0.0;
  for (int t = 1; t <= triangulation.NbTriangles(); ++t) {
    int a = 0;
    int b = 0;
    int c = 0;
    triangulation.Triangle(t).Get(a, b, c);
    const gp_Pnt pa = triangulation.Node(a);
    twice += gp_Vec(pa, triangulation.Node(b)).Crossed(gp_Vec(pa, triangulation.Node(c))).Magnitude();
  }
  return 0.5 * twice;
}

// A letter's face with its opening: on the large cylinder, of two loops.
bool has_opening(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Cylinder || surface.Cylinder().Radius() < 2000.0) {
    return false;
  }
  int loops = 0;
  for (TopExp_Explorer it(face, TopAbs_WIRE); it.More(); it.Next()) {
    ++loops;
  }
  return loops == 2;
}

void check_opening(const TopoDS_Face& face, const std::string& what) {
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> triangulation = BRep_Tool::Triangulation(face, location);
  CHECK(!triangulation.IsNull() && triangulation->HasUVNodes(), what);
  if (triangulation.IsNull() || !triangulation->HasUVNodes()) {
    return;
  }
  const TopoDS_Wire outer = BRepTools::OuterWire(face);
  for (TopExp_Explorer wires(face, TopAbs_WIRE); wires.More(); wires.Next()) {
    const bool opening = !wires.Current().IsSame(outer);
    int sides = 0;
    for (TopExp_Explorer edges(wires.Current(), TopAbs_EDGE); edges.More(); edges.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
      ++sides;
      const occ::handle<Poly_PolygonOnTriangulation>& polygon =
          BRep_Tool::PolygonOnTriangulation(edge, triangulation, location);
      CHECK(!polygon.IsNull() && polygon->NbNodes() >= 10, what + ": a side cut along its curve");
      if (!opening) {
        continue;
      }
      // The point halfway along the side, from the middle of the chord
      // between its ends: half the way there is in the opening, and as far
      // beyond it again is in the letter.
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
      CHECK(!curve.IsNull(), what);
      if (curve.IsNull()) {
        continue;
      }
      const gp_XY middle = (curve->Value(first).XY() + curve->Value(last).XY()) * 0.5;
      const gp_XY side = curve->Value(0.5 * (first + last)).XY() - middle;
      CHECK(!covered(*triangulation, middle + side * 0.5), what + ": the opening's half is open");
      CHECK(!covered(*triangulation, middle + side * 0.9), what + ": the opening is open to its side");
      CHECK(covered(*triangulation, middle + side * 1.5), what + ": the letter beside the opening is there");
    }
    CHECK(sides == 2, what);
  }
  GProp_GProps properties;
  BRepGProp::SurfaceProperties(face, properties);
  const double area = properties.Mass();
  CHECK(std::abs(triangles_area(*triangulation) - area) <= 0.01 * area, what + ": the triangles' area is the face's");
}

// The openings of the letters among `shapes`: eight, all open.
void check_openings(const std::vector<TopoDS_Shape>& shapes, const std::string& what) {
  int found = 0;
  for (const TopoDS_Shape& shape : shapes) {
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      if (has_opening(face)) {
        ++found;
        check_opening(face, what + ", opening " + std::to_string(found));
      }
    }
  }
  CHECK(found == 8, what);
}

std::vector<TopoDS_Shape> shapes_of(const std::string& path) {
  std::vector<TopoDS_Shape> shapes;
  for (const mitcad::io::Body& body : mitcad::io::read_step(path)) {
    shapes.push_back(body.shape);
  }
  return shapes;
}

// The bodies of a file meshed for the view, then again, then copies of the
// letters with their triangulations.
void check_file(const std::string& path, std::size_t bodies, int faces, const std::string& what) {
  const std::vector<TopoDS_Shape> shapes = shapes_of(path);
  int read = 0;
  for (const TopoDS_Shape& shape : shapes) {
    read += faces_of(shape);
  }
  std::printf("view_letter_openings_reported: %s: %zu bodies, %d faces\n", what.c_str(), shapes.size(), read);
  CHECK(shapes.size() == bodies, what);
  CHECK(read == faces, what);

  mitcad::io::MeshReport cold;
  CHECK(mitcad::io::mesh_all_in_place(shapes, mitcad::viewMeshOptions(), Message_ProgressRange(), &cold) == shapes.size(), what);
  CHECK(cold.failed == 0 && cold.meshed > 0, what);
  check_openings(shapes, what + ", meshed");

  mitcad::io::MeshReport warm;
  CHECK(mitcad::io::mesh_all_in_place(shapes, mitcad::viewMeshOptions(), Message_ProgressRange(), &warm) == shapes.size(), what);
  CHECK(warm.meshed == 0, what + ", meshed again");
  check_openings(shapes, what + ", meshed again");

  // As a command's result is meshed: the faces take the originals'
  // triangulations, the meshing makes the others. A copy is refused a
  // triangulation that does not lie on its face within twice the face's
  // tolerances (io::triangulation_on_face), and some of these are: an edge's
  // parameter curve goes through points of its curve in space, where the
  // tolerance is measured too (within 1e-5 mm), and runs up to 0.008 mm
  // beside it between them. Such a face is meshed again, and right.
  std::vector<TopoDS_Shape> letters;
  std::size_t given = 0;
  for (const TopoDS_Shape& shape : shapes) {
    if (faces_of(shape) == 6) {
      std::size_t on_face = 0;
      for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
        if (mitcad::io::triangulation_on_face(TopoDS::Face(it.Current()))) {
          ++on_face;
        }
      }
      const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, false, false).Shape();
      const std::size_t taken = mitcad::io::reuse_triangulations(copy, {shape});
      CHECK(taken == on_face, what + ", taken over: every triangulation that lies on its face");
      given += taken;
      letters.push_back(copy);
    }
  }
  CHECK(letters.size() == 4, what);
  mitcad::io::MeshReport reused;
  CHECK(mitcad::io::mesh_all_in_place(letters, mitcad::viewMeshOptions(), Message_ProgressRange(), &reused) ==
            letters.size(),
        what + ", taken over");
  std::printf("view_letter_openings_reported: %s: %zu of 24 faces taken over, %zu kept, %zu meshed\n", what.c_str(),
              given, reused.kept, reused.meshed);
  CHECK(given > 0 && reused.failed == 0 && reused.kept + reused.meshed == 24, what + ", taken over");
  check_openings(letters, what + ", taken over");
}

void check_reported_letters(const std::filesystem::path& work) {
  const std::string text = reported_text();
  if (text.empty()) {
    std::printf("view_letter_openings_reported: skipped (MITCAD_MITCAD_REPORTED has no cloud-2577 file %s)\n",
                kContentId);
    return;
  }
  std::filesystem::create_directories(work);
  const std::string control = (work / "letters.step").string();
  write_text(control, text);
  check_file(control, 4, 24, "the reported letters");

  int replaced = 0;
  const std::string plain = (work / "letters-in-space.step").string();
  write_text(plain, without_parameter_curves(text, replaced));
  CHECK(replaced == 48, "the letters' edges given in space");
  check_file(plain, 4, 24, "the letters given in space");

  const std::vector<mitcad::io::Body> letters = mitcad::io::read_step(control);
  for (const bool first : {true, false}) {
    std::vector<mitcad::io::Body> bodies = prisms();
    bodies.insert(first ? bodies.begin() : bodies.end(), letters.begin(), letters.end());
    const std::string what = first ? "the letters first in an assembly" : "the letters last in an assembly";
    const std::string assembly = (work / (first ? "assembly-first.step" : "assembly-last.step")).string();
    mitcad::io::write_step(assembly, bodies);
    const std::string in_space = without_parameter_curves(bytes_of(assembly), replaced);
    CHECK(replaced >= 48, what);
    write_text(assembly, in_space);
    check_file(assembly, 172, 43032, what);
  }
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(view_letter_openings_reported) {
  if (argc != 2) {
    return 2;
  }
  try {
    check_reported_letters(argv[1]);
  } catch (const Standard_Failure& error) {
    std::fprintf(stderr, "OCCT: %s\n", error.what());
    return 1;
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s\n", error.what());
    return 1;
  }
  return failures == 0 ? 0 : 1;
}
