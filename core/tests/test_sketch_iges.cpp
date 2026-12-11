// SPDX-License-Identifier: MIT
// A whole-body section sketch written to DXF and IGES (mitcad#3540, GitHub
// mitcad/Mitcad#1163) with the real kernel, through the document API.
//
// Parts (one ctest each; the second argument is a directory for the
// files):
//   section: a 60 x 40 x 20 block with a 10 mm hole through it, cut by a
//     plane parallel to its base (origin off the model origin): a
//     whole-body Intersect, linked, gives the outline and the hole, and
//     export_sketch writes them to a DXF and an IGES file without picking
//     curve by curve, the same number of curves in both. Read back with
//     OCCT's IGES reader: free curves only (no faces), every point at z = 0
//     (sketch coordinates), the box where the sketch's frame puts the
//     section, the length of the outline and the hole, millimetres in the
//     header. The body's volume and the sketch are as they were; the hole
//     made 12 mm before the next export is in its file.
//   oblique: the same block cut by a plane tilted 30 degrees about the
//     block's long axis through the hole: an outline of lines and the
//     hole's ellipse, apart from each other; written in inches, read back
//     in millimetres: planar, curved, the same lengths and box as the
//     section has in the sketch, the inch in the header.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <limits>
#include <string>
#include <system_error>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAbs_CurveType.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <IGESControl_Controller.hxx>
#include <IGESControl_Reader.hxx>
#include <IGESData_GlobalSection.hxx>
#include <IGESData_IGESModel.hxx>
#include <Interface_Static.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

namespace fs = std::filesystem;

constexpr double kPi = 3.14159265358979323846;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_sketch_iges.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

bool near(double a, double b, double tolerance) { return std::abs(a - b) <= tolerance; }

// A number in JSON, to the last digit.
std::string num(double value) {
  char text[32];
  std::snprintf(text, sizeof text, "%.17g", value);
  return text;
}

std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

std::string json_path(const fs::path& path) {
  std::string out = "\"";
  for (const char c : path.generic_string()) {
    if (c == '"' || c == '\\') {
      out += '\\';
    }
    out += c;
  }
  return out + "\"";
}

// The number after `"key":` in a compact JSON text, at or after `from`;
// NaN when there is none.
double number_of(const std::string& json, const std::string& key, std::size_t from = 0) {
  const std::string pattern = "\"" + key + "\":";
  const std::size_t at = json.find(pattern, from);
  if (at == std::string::npos) {
    return std::numeric_limits<double>::quiet_NaN();
  }
  return std::strtod(json.c_str() + at + pattern.size(), nullptr);
}

// The three numbers of `"key":[x,y,z]` after `"frame":` in a sketch query.
struct Vec3 {
  double x = 0.0;
  double y = 0.0;
  double z = 0.0;
};

Vec3 frame_vector(const std::string& sketch, const std::string& key) {
  Vec3 out;
  const std::size_t frame = sketch.find("\"frame\":");
  const std::string pattern = "\"" + key + "\":[";
  const std::size_t at = frame == std::string::npos ? std::string::npos : sketch.find(pattern, frame);
  CHECK(at != std::string::npos);
  if (at == std::string::npos) {
    return out;
  }
  char* end = nullptr;
  const char* text = sketch.c_str() + at + pattern.size();
  out.x = std::strtod(text, &end);
  out.y = std::strtod(end + 1, &end);
  out.z = std::strtod(end + 1, &end);
  return out;
}

double dot(const Vec3& a, const Vec3& b) { return a.x * b.x + a.y * b.y + a.z * b.z; }

Vec3 minus(const Vec3& a, const Vec3& b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }

// A sketch's 2D box: where model points lie in its frame.
struct Box2 {
  double x0 = std::numeric_limits<double>::max();
  double y0 = std::numeric_limits<double>::max();
  double x1 = -std::numeric_limits<double>::max();
  double y1 = -std::numeric_limits<double>::max();

  void add(double x, double y) {
    x0 = std::min(x0, x);
    y0 = std::min(y0, y);
    x1 = std::max(x1, x);
    y1 = std::max(y1, y);
  }
};

Box2 in_frame(const std::string& sketch, const std::vector<Vec3>& points) {
  const Vec3 origin = frame_vector(sketch, "origin");
  const Vec3 x_axis = frame_vector(sketch, "x_axis");
  const Vec3 y_axis = frame_vector(sketch, "y_axis");
  Box2 box;
  for (const Vec3& p : points) {
    box.add(dot(minus(p, origin), x_axis), dot(minus(p, origin), y_axis));
  }
  return box;
}

// What an IGES file holds, read back by OCCT's reader in millimetres.
struct ReadBack {
  bool read = false;
  int unit_flag = 0; // the header's unit: 1 inch, 2 millimetre
  int edges = 0;
  int curved = 0; // edges that are not straight
  int faces = 0;
  double length = 0.0;
  double z_max = 0.0; // the largest |z| of the points sampled
  Box2 box;
};

ReadBack read_back(const fs::path& path) {
  ReadBack out;
  IGESControl_Controller::Init();
  Interface_Static::SetCVal("xstep.cascade.unit", "MM");
  IGESControl_Reader reader;
  if (reader.ReadFile(path.string().c_str()) != IFSelect_RetDone) {
    return out;
  }
  out.read = true;
  out.unit_flag = reader.IGESModel()->GlobalSection().UnitFlag();
  reader.TransferRoots();
  const TopoDS_Shape shape = reader.OneShape();
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    ++out.faces;
  }
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(it.Current()));
    ++out.edges;
    if (curve.GetType() != GeomAbs_Line) {
      ++out.curved;
    }
    out.length += GCPnts_AbscissaPoint::Length(curve);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    for (int i = 0; i <= 32; ++i) {
      const gp_Pnt p = curve.Value(first + (last - first) * i / 32.0);
      out.box.add(p.X(), p.Y());
      out.z_max = std::max(out.z_max, std::abs(p.Z()));
    }
  }
  return out;
}

void report(const char* what, const ReadBack& r) {
  std::printf("%s: unit %d, %d edges (%d curved), %d faces, length %.6f, |z| %.3g, box %.6f %.6f %.6f %.6f\n", what,
              r.unit_flag, r.edges, r.curved, r.faces, r.length, r.z_max, r.box.x0, r.box.y0, r.box.x1, r.box.y1);
}

bool same_box(const Box2& a, const Box2& b, double tolerance) {
  return near(a.x0, b.x0, tolerance) && near(a.y0, b.y0, tolerance) && near(a.x1, b.x1, tolerance) &&
         near(a.y1, b.y1, tolerance);
}

// The cylinder of the hole (F2) of `diameter` at the block's middle.
std::string hole(double diameter) {
  return R"({"type": "cylinder", "plane": "xy", "center": [30, 20], "diameter": )" + num(diameter) +
         R"(, "height": 80, "symmetric": true, "operation": "new_body"})";
}

// A 60 x 40 x 20 block (F1.b0) with a hole of `diameter` through it at
// (30, 20), and the plane (F4) given; then a sketch on it (F5) with the
// whole body's section, linked.
void holed_block_section(mitcad::Document& document, double diameter, const std::string& plane) {
  run(document, R"({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 60,)"
                R"( "width": 40, "height": 20, "operation": "new_body"}})");
  run(document, R"({"cmd": "add_feature", "def": )" + hole(diameter) + "}");
  run(document, R"({"cmd": "add_feature", "def": {"type": "combine", "target": "F1.b0", "tools": ["F2.b0"],)"
                R"( "operation": "cut"}})");
  run(document, R"({"cmd": "add_feature", "def": {"type": "construction_plane", "definition": )" + plane + "}}");
  run(document, R"({"cmd": "sketch.create", "plane": "F4"})");
  // Create › Project / Intersect › Intersect with the whole body picked.
  run(document, R"({"cmd": "sketch.project", "sketch": "F5", "body": "F1.b0", "linked": true, "section": true})");
}

void section(const fs::path& dir) {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  // Parallel to the base at half height, its origin off the model's.
  holed_block_section(*document, 10.0,
                      R"({"type": "fixed", "origin": [10, 5, 10], "x_axis": [1, 0, 0], "y_axis": [0, 1, 0]})");
  const auto body = document->body_shape("F1.b0");
  CHECK(body != nullptr);
  const double volume = body ? mitcad::geometry::volume(*body) : 0.0;
  CHECK(near(volume, 48000.0 - kPi * 25.0 * 20.0, 1e-3));
  const std::string sketch(document->query(R"({"query": "sketch", "uid": "F5"})"));

  // The same section to DXF and to IGES.
  const fs::path dxf = dir / "section.dxf";
  const fs::path igs = dir / "section.igs";
  const std::string to_dxf = run(*document, R"({"cmd": "export_sketch", "sketch": "F5", "points": false, "path": )" +
                                                json_path(dxf) + "}");
  const std::string to_iges =
      run(*document, R"({"cmd": "export_sketch", "sketch": "F5", "path": )" + json_path(igs) + "}");
  std::printf("dxf: %s\niges: %s\n", to_dxf.c_str(), to_iges.c_str());
  CHECK(contains(to_iges, R"("format":"iges")"));
  CHECK(contains(to_iges, R"("units":"mm")"));
  const double curves = number_of(to_iges, "curves");
  CHECK(curves >= 5.0);
  CHECK(number_of(to_dxf, "entities") == curves);
  CHECK(fs::exists(dxf) && fs::file_size(dxf) > 0);

  const ReadBack r = read_back(igs);
  report("section", r);
  CHECK(r.read);
  CHECK(r.unit_flag == 2);
  CHECK(r.faces == 0);
  CHECK(r.edges == static_cast<int>(curves));
  CHECK(r.curved >= 1);
  CHECK(r.z_max < 1e-6);
  CHECK(near(r.length, 200.0 + 10.0 * kPi, 1e-3));
  // In the sketch's coordinates: the block's outline at the plane.
  const Box2 expected = in_frame(sketch, {{0.0, 0.0, 10.0}, {60.0, 40.0, 10.0}});
  CHECK(same_box(r.box, expected, 1e-4));
  CHECK(same_box(expected, Box2{-10.0, -5.0, 50.0, 35.0}, 1e-9));

  // The body and the sketch are as they were.
  const auto after = document->body_shape("F1.b0");
  CHECK(after != nullptr && near(mitcad::geometry::volume(*after), volume, 1e-9));
  CHECK(std::string(document->query(R"({"query": "sketch", "uid": "F5"})")) == sketch);

  // A 12 mm hole before the next export: in its file.
  run(*document, R"({"cmd": "edit_feature", "uid": "F2", "def": )" + hole(12.0) + "}");
  const fs::path wider = dir / "wider.igs";
  run(*document, R"({"cmd": "export_sketch", "sketch": "F5", "path": )" + json_path(wider) + "}");
  const ReadBack w = read_back(wider);
  report("wider", w);
  CHECK(w.read && w.faces == 0 && w.z_max < 1e-6);
  CHECK(near(w.length, 200.0 + 12.0 * kPi, 1e-3));
}

void oblique(const fs::path& dir) {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  // Tilted 30 degrees about the block's long axis, through the hole's axis
  // at half height.
  const double c = std::cos(kPi / 6.0);
  const double s = std::sin(kPi / 6.0);
  holed_block_section(*document, 10.0,
                      R"({"type": "fixed", "origin": [30, 20, 10], "x_axis": [1, 0, 0], "y_axis": [0, )" + num(c) +
                          ", " + num(s) + "]}");
  const std::string sketch(document->query(R"({"query": "sketch", "uid": "F5"})"));
  const fs::path igs = dir / "oblique.igs";
  const std::string result = run(*document, R"({"cmd": "export_sketch", "sketch": "F5", "units": "in", "path": )" +
                                                json_path(igs) + "}");
  std::printf("iges: %s\n", result.c_str());
  CHECK(contains(result, R"("units":"in")"));

  const ReadBack r = read_back(igs);
  report("oblique", r);
  CHECK(r.read);
  CHECK(r.unit_flag == 1);
  CHECK(r.faces == 0);
  CHECK(r.edges == static_cast<int>(number_of(result, "curves")));
  CHECK(r.curved >= 1);
  CHECK(r.z_max < 1e-6);
  // The plane meets the top and the bottom 20 mm either side of its
  // origin along its y axis: an outline 60 x 40 in the sketch, and the
  // hole's ellipse of half axes 5 and 5 / cos 30 degrees.
  const double a = 5.0 / c;
  const double b = 5.0;
  const double ellipse = kPi * (3.0 * (a + b) - std::sqrt((3.0 * a + b) * (a + 3.0 * b)));
  CHECK(near(r.length, 200.0 + ellipse, 1e-2));
  std::vector<Vec3> corners;
  for (const double u : {-30.0, 30.0}) {
    for (const double t : {-20.0, 20.0}) {
      corners.push_back({30.0 + u, 20.0 + t * c, 10.0 + t * s});
    }
  }
  CHECK(same_box(r.box, in_frame(sketch, corners), 1e-4));
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(sketch_iges) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (argc < 3 || (part != "section" && part != "oblique")) {
    std::fprintf(stderr, "usage: sketch_iges section|oblique <dir>\n");
    return 2;
  }
  const fs::path dir = argv[2];
  std::error_code error;
  fs::create_directories(dir, error);
  if (part == "section") {
    section(dir);
  } else {
    oblique(dir);
  }
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("sketch_iges %s passed\n", part.c_str());
  return 0;
}
