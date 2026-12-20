// SPDX-License-Identifier: MIT
// The surface loft with four rails of the reported design of GitHub
// mitcad/Mitcad#1778 (mitcad#5697; never committed, found by
// tests/loft-rails-tangent-reported-test.cmake), through the model and the
// real kernel. The design: one component, Loft2 (F10), a surface loft
// through three closed fitted splines (Sketch3, Sketch4, Sketch5 on planes
// 1, 71.5 and 243 mm along) guided by four fitted spline rails (Sketch1's
// c1 and c13, Sketch2's c1 and c10), whose sheet is Body2 (F10.b0). Its
// four faces, one between each two neighbouring rails, met along the rails
// at creases of up to 24 degrees between the sections, and Thicken of the
// sheet ran into the kernel's time limit (mitcad#5672).
//
// Now the two faces along each rail are tangent: their normals within
// 1e-5 rad along every edge two faces share. The rails still lie on the
// sheet: each rail edge of the loft with Sketch1's two rails alone, and of
// the loft with Sketch2's two alone (each lies on its rails within the
// loft's own check), lies on the four-rail sheet within 1e-3 mm. Those
// two-rail sheets are tangent across their rails too. Thicken of the
// four-rail sheet by 1 mm (New Body, not symmetric) is previewed within the
// normal time as a valid solid.
//
// The test runs with MITCAD_TRACE_LOFT_BENDS set (the cmake script sets
// it): the log says for each rail how far apart the faces' normals were
// before the bends, after them and once made tangent.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/shape.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

namespace fs = std::filesystem;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_loft_rails_tangent_reported.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;
constexpr double kTangent = 1.0e-5; // rad
constexpr double kOnSheet = 1.0e-3; // mm

void step(const std::string& what) {
  std::printf("%s\n", what.c_str());
  std::fflush(stdout);
}

std::string read_text(const fs::path& path) {
  std::ifstream in(path, std::ios::binary);
  return std::string(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
}

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    return std::string("error: ") + error.what();
  }
}

std::string preview(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.preview(json));
  } catch (const rust::Error& error) {
    return std::string("error: ") + error.what();
  }
}

// The loft's definition as the design stores it, with the rails `rails`.
std::string loft(const std::string& rails) {
  return std::string(R"({"type": "loft", "sections": [)"
                     R"({"type": "curves", "sketch": "F6", "curves": ["c5"], "chain": true},)"
                     R"( {"type": "curves", "sketch": "F7", "curves": ["c5"], "chain": true},)"
                     R"( {"type": "curves", "sketch": "F8", "curves": ["c5"], "chain": true}],)"
                     R"( "rails": [)") +
         rails + R"(], "surface": true, "operation": "new_body", "tangent_edges": "merge"})";
}

constexpr const char* kSketch1Rails = R"({"sketch": "F1", "curves": ["c1"], "chain": true},)"
                                      R"( {"sketch": "F1", "curves": ["c13"], "chain": true})";
constexpr const char* kSketch2Rails = R"({"sketch": "F2", "curves": ["c1"], "chain": true},)"
                                      R"( {"sketch": "F2", "curves": ["c10"], "chain": true})";

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int count = 0;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The unit normal of the face (as it is oriented) where its edge's
// parameter is t.
gp_Vec normal_along(const TopoDS_Edge& edge, const TopoDS_Face& face, double t) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
  if (pcurve.IsNull()) {
    return gp_Vec(0, 0, 0);
  }
  const gp_Pnt2d uv = pcurve->Value(t);
  const BRepAdaptor_Surface surface(face, false);
  gp_Pnt p;
  gp_Vec su;
  gp_Vec sv;
  surface.D1(uv.X(), uv.Y(), p, su, sv);
  gp_Vec n = su.Crossed(sv);
  if (n.Magnitude() <= 1.0e-12) {
    return gp_Vec(0, 0, 0);
  }
  n.Normalize();
  return face.Orientation() == TopAbs_REVERSED ? -n : n;
}

// The edges two faces of the sheet share (its rails' edges), each with the
// largest angle between the faces' normals along it (65 places; pi where a
// face has no normal there).
std::vector<std::pair<TopoDS_Edge, double>> shared_edges(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> map;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, map);
  std::vector<std::pair<TopoDS_Edge, double>> edges;
  for (int i = 1; i <= map.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(map.FindKey(i));
    if (map(i).Extent() != 2 || BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const TopoDS_Face& a = TopoDS::Face(map(i).First());
    const TopoDS_Face& b = TopoDS::Face(map(i).Last());
    if (a.IsSame(b)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    double worst = 0.0;
    for (int k = 0; k <= 64; ++k) {
      const double t = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 64;
      const gp_Vec na = normal_along(edge, a, t);
      const gp_Vec nb = normal_along(edge, b, t);
      worst = std::max(worst, na.Magnitude() > 0.5 && nb.Magnitude() > 0.5 ? na.Angle(nb) : kPi);
    }
    edges.emplace_back(edge, worst);
  }
  return edges;
}

// The sheet Body2 at the loft's current rails (`what` names them): a valid
// sheet of `faces` faces, tangent across every rail. Its rail edges.
std::vector<TopoDS_Edge> tangent_sheet(mitcad::Document& document, const std::string& what, int faces,
                                       TopoDS_Shape* sheet_out = nullptr) {
  run(document, R"({"cmd": "recompute"})");
  const auto sheet = document.body_shape("F10.b0");
  CHECK(sheet != nullptr);
  if (!sheet) {
    // What the timeline says of the loft (F10), its error among it, so that
    // the log shows why it made no sheet.
    std::string timeline;
    try {
      timeline = std::string(document.query(R"({"query": "timeline"})"));
    } catch (const rust::Error& error) {
      timeline = std::string("error: ") + error.what();
    }
    const std::size_t at = timeline.find(R"("uid":"F10")");
    const std::size_t from = at == std::string::npos ? 0 : (at > 300 ? at - 300 : 0);
    std::printf("%s: no sheet; the timeline at the loft: %.900s\n", what.c_str(), timeline.substr(from).c_str());
    return {};
  }
  const TopoDS_Shape& shape = sheet->occt();
  if (sheet_out != nullptr) {
    *sheet_out = shape;
  }
  CHECK(count_of(shape, TopAbs_SOLID) == 0);
  CHECK(count_of(shape, TopAbs_FACE) == faces);
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  std::vector<TopoDS_Edge> rails;
  for (const auto& [edge, crease] : shared_edges(shape)) {
    std::printf("%s: a rail edge: the faces' normals %.3g rad apart at most\n", what.c_str(), crease);
    CHECK(crease <= kTangent);
    rails.push_back(edge);
  }
  CHECK(static_cast<int>(rails.size()) == faces);
  return rails;
}

// The largest distance from 17 points along the edge to the shape.
double off_shape(const TopoDS_Edge& edge, const TopoDS_Shape& shape) {
  const BRepAdaptor_Curve curve(edge);
  double worst = 0.0;
  for (int k = 0; k <= 16; ++k) {
    const gp_Pnt p = curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 16);
    BRepExtrema_DistShapeShape d(BRepBuilderAPI_MakeVertex(p).Vertex(), shape);
    worst = std::max(worst, d.IsDone() && d.NbSolution() > 0 ? d.Value() : 1.0e9);
  }
  return worst;
}

void loft_rails(const fs::path& design) {
  step("load");
  rust::Box<mitcad::Document> document = mitcad::load_document(read_text(design));

  step("four rails");
  TopoDS_Shape four;
  tangent_sheet(*document, "four rails", 4, &four);

  // Thicken by 1 mm, New Body, not symmetric, as the reporter set it.
  step("four rails: Thicken 1 mm preview starts");
  const auto start = std::chrono::steady_clock::now();
  const std::string answer =
      preview(*document, R"({"cmd": "add_feature", "def": {"type": "thicken", "bodies": ["F10.b0"], "thickness": 1,)"
                         R"( "symmetric": false, "operation": "new_body", "participants": []}})");
  const double took = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("four rails, Thicken 1 mm: %.2f s: %.400s\n", took, answer.c_str());
  CHECK(took < 120.0);
  CHECK(contains(answer, R"("status":"ok")"));
  std::shared_ptr<mitcad::geometry::Shape> made;
  for (int n = 11; n <= 16 && !made; ++n) {
    if (auto body = document->preview_body_shape("F" + std::to_string(n) + ".b0")) {
      made = std::shared_ptr<mitcad::geometry::Shape>(body);
    }
  }
  CHECK(made != nullptr);
  if (made) {
    CHECK(count_of(made->occt(), TopAbs_SOLID) >= 1);
    CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  }

  // Each two of the rails alone: their lofts' rail edges lie on the rails,
  // so on the four-rail sheet.
  std::vector<std::pair<std::string, TopoDS_Edge>> rails;
  for (const auto& [what, pair] : {std::pair<const char*, const char*>{"Sketch1's rails", kSketch1Rails},
                                   {"Sketch2's rails", kSketch2Rails}}) {
    step(std::string(what) + ": the loft edited");
    const std::string edited =
        run(*document, R"({"cmd": "edit_feature", "uid": "F10", "def": )" + loft(pair) + "}");
    CHECK(!contains(edited, "error: "));
    for (const TopoDS_Edge& edge : tangent_sheet(*document, what, 2)) {
      rails.emplace_back(what, edge);
    }
  }
  CHECK(rails.size() == 4);
  if (!four.IsNull()) {
    for (const auto& [what, edge] : rails) {
      const double off = off_shape(edge, four);
      std::printf("%s: a rail %.3g mm off the four-rail sheet at most\n", what.c_str(), off);
      CHECK(off <= kOnSheet);
    }
  }

  // Back to the four rails: the sheet as before.
  run(*document, R"({"cmd": "edit_feature", "uid": "F10", "def": )" +
                     loft(std::string(kSketch1Rails) + ", " + kSketch2Rails) + "}");
  tangent_sheet(*document, "four rails again", 4);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(loft_rails_tangent_reported) {
  const fs::path design = argc > 1 ? fs::path(argv[1]) : fs::path();
  if (design.empty() || !fs::is_regular_file(design)) {
    std::fprintf(stderr, "usage: loft_rails_tangent_reported <design>\n");
    return 2;
  }
  loft_rails(design);
  if (failures == 0) {
    std::puts("loft_rails_tangent_reported: all checks passed");
  }
  return failures == 0 ? 0 : 1;
}
