// SPDX-License-Identifier: MIT
// Physical Properties of assemblies of heavy curved bodies (the review of
// mitcad#8051, GitHub #2108: minutes for about 250 parts in several
// sub-assemblies) through the model and the real kernel.
//
// Two bodies are copied at sizes of their own, so that no two are alike: a
// lofted knob of 200 side faces between spline edges, and a rod with a
// modelled thread. `distinct`: 100 different bodies in five sub-assemblies,
// first only moved, then each sub-assembly turned its own way. `repeated`:
// 50 bodies in five sub-assemblies placed five times, some turned. The
// passes over the geometry are counted: a body is integrated once, and boxed
// once for each way it is turned. The times of the query and of its parts,
// and of the ways before it, are printed for a reader and checked nowhere.
//
// With 250 different bodies (50 parts a sub-assembly, as in the report) the
// whole test took 21 to 38 s. The first query then, debug build, OCCT's
// release library:
//   one body after another, 32 threads, K68: 88.4 s moved, 19.7 s turned,
//     36.4 s repeated;
//   on all cores and with the closer boxes, 20 threads of another machine,
//     seven runs from K80 to K91: 8.9 to 15.4 s, 1.3 to 1.9 s, 2.6 to 4.8 s.
// The steps of v0.98.0 printed below, without its box, add up to 56 to 119 s
// for the 250 in the same seven runs (a sum, not a run of v0.98.0).

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <ctime>
#include <functional>
#include <memory>
#include <string>
#include <thread>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "bridge/shape.hpp"
#include "bundled_test.hpp"
#include "mitcad/analysis/common.hpp"
#include "mitcad/analysis/properties.hpp"
#include "mitcad/analysis/trimmed_box.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"

namespace {

using mitcad::geometry::Affine;
using mitcad::geometry::Shape;

constexpr double kPi = 3.14159265358979323846;
constexpr int kUnits = 5;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_physical_properties_heavy.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

double since(std::chrono::steady_clock::time_point start) {
  return std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - start).count();
}

std::string run(mitcad::Document& document, const std::string& json) {
  try {
    std::string result(document.command(json));
    if (result.find("\"error\":\"") != std::string::npos) {
      std::fprintf(stderr, "%s: %s\n", json.c_str(), result.c_str());
      ++failures;
    }
    return result;
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

std::string number(double value) {
  char text[40];
  std::snprintf(text, sizeof(text), "%.17g", value);
  return text;
}

// A turn about Z by `angle`, then a move.
std::string place(double x, double y, double z, double angle = 0.0) {
  return R"({"translation": [)" + number(x) + ", " + number(y) + ", " + number(z) +
         R"(], "rotation": {"axis": [0, 0, 1], "angle": )" + number(angle) + "}}";
}

// A knob lofted smoothly through seven rings of 200 bulging spline edges.
TopoDS_Shape knob() {
  constexpr int kSides = 200;
  constexpr int kRings = 7;
  BRepOffsetAPI_ThruSections loft(true, false, 1.0e-4);
  loft.CheckCompatibility(false);
  for (int ring = 0; ring < kRings; ++ring) {
    const double z = 8.0 * ring;
    const double radius = 20.0 + 4.0 * std::sin(1.1 * ring);
    const double turn = 0.05 * ring;
    const auto at = [&](double side, double reach) {
      const double a = turn + 2.0 * kPi * side / kSides;
      return gp_Pnt(reach * radius * std::cos(a), reach * radius * std::sin(a), z);
    };
    std::vector<TopoDS_Vertex> corners;
    for (int k = 0; k < kSides; ++k) {
      corners.push_back(BRepBuilderAPI_MakeVertex(at(k, 1.0)));
    }
    BRepBuilderAPI_MakeWire wire;
    for (int k = 0; k < kSides; ++k) {
      NCollection_Array1<gp_Pnt> poles(1, 4);
      poles.SetValue(1, at(k, 1.0));
      poles.SetValue(2, at(k + 1.0 / 3.0, 1.015));
      poles.SetValue(3, at(k + 2.0 / 3.0, 1.015));
      poles.SetValue(4, at(k + 1.0, 1.0));
      const occ::handle<Geom_BezierCurve> curve = new Geom_BezierCurve(poles);
      wire.Add(BRepBuilderAPI_MakeEdge(curve, corners[static_cast<std::size_t>(k)],
                                       corners[static_cast<std::size_t>((k + 1) % kSides)]));
    }
    loft.AddWire(wire.Wire());
  }
  loft.Build();
  return loft.IsDone() ? loft.Shape() : TopoDS_Shape();
}

// A rod 10 across and 30 long, threaded M10x1.5 over 24 of it.
TopoDS_Shape threaded_rod() {
  auto document = mitcad::new_document();
  run(*document, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
      "diameter": 10, "height": 30, "operation": "new_body"}})");
  run(*document, R"({"cmd": "add_feature", "def": {"type": "thread", "faces": [{"body": "F1.b0",
      "face": "F1:side0"}], "thread": {"designation": "M10x1.5", "class": "6g"}, "modeled": true,
      "length": 24}})");
  const std::shared_ptr<Shape> body = document->body_shape("F1.b0");
  return body ? body->occt() : TopoDS_Shape();
}

// The two bodies, each asked for at a size nobody asked for before: what is
// kept of one body says nothing of the next.
class Bodies {
public:
  Bodies() {
    auto start = std::chrono::steady_clock::now();
    m_sources[0] = knob();
    std::printf("the knob made in %.0f ms\n", since(start));
    start = std::chrono::steady_clock::now();
    m_sources[1] = threaded_rod();
    std::printf("the threaded rod made in %.0f ms\n", since(start));
    for (const TopoDS_Shape& source : m_sources) {
      std::printf("%d faces\n", source.IsNull() ? 0 : Shape(source).face_count());
    }
  }

  bool made() const { return !m_sources[0].IsNull() && !m_sources[1].IsNull(); }

  TopoDS_Shape next(int kind) {
    gp_Trsf size;
    size.SetScaleFactor(1.0 + 1.0e-4 * ++m_made);
    return BRepBuilderAPI_Transform(m_sources[static_cast<std::size_t>(kind)], size, true).Shape();
  }

private:
  std::array<TopoDS_Shape, 2> m_sources;
  int m_made = 0;
};

// The mean time of a step over five bodies of a kind, each a new one.
void time_step(Bodies& bodies, int kind, const char* what, const std::function<void(const Shape&)>& step) {
  constexpr int kTimes = 5;
  double ms = 0.0;
  for (int k = 0; k < kTimes; ++k) {
    const Shape body(bodies.next(kind));
    const auto start = std::chrono::steady_clock::now();
    step(body);
    ms += since(start);
  }
  std::printf("  %-52s %9.2f ms a body\n", what, ms / kTimes);
  std::fflush(stdout);
}

void time_steps(Bodies& bodies) {
  Affine tilt;
  tilt.linear = {{{std::cos(0.6), -std::sin(0.6), 0.0}, {std::sin(0.6), std::cos(0.6), 0.0}, {0.0, 0.0, 1.0}}};
  tilt.translation = {120.0, -30.0, 5.0};
  for (int kind = 0; kind < 2; ++kind) {
    std::printf("%s:\n", kind == 0 ? "the knob" : "the threaded rod");
    time_step(bodies, kind, "integrals, volume and surface apart (v0.98.0)", [](const Shape& body) {
      mitcad::analysis::volume_properties(body.occt(), true);
      mitcad::analysis::surface_properties(body.occt());
    });
    time_step(bodies, kind, "bounds beside the integrals (v0.98.0)",
              [](const Shape& body) { mitcad::analysis::bounds(body.occt()); });
    time_step(bodies, kind, "integrals in one pass",
              [](const Shape& body) { mitcad::analysis::BodyIntegrals(body.occt()).properties(7.85); });
    time_step(bodies, kind, "box, not turned", [](const Shape& body) { mitcad::geometry::bounding_box(body); });
    time_step(bodies, kind, "box, turned (each rotation once)",
              [&](const Shape& body) { mitcad::geometry::placed_bounding_box(body, tilt); });
  }
}

std::size_t count_of(const std::string& text, const std::string& part) {
  std::size_t found = 0;
  for (std::size_t at = text.find(part); at != std::string::npos; at = text.find(part, at + 1)) {
    ++found;
  }
  return found;
}

struct Asked {
  std::string answer;
  std::size_t integrated = 0;
  std::size_t boxed = 0;
};

Asked ask(const mitcad::Document& document, const char* what) {
  Asked asked;
  const std::size_t integrated = mitcad::analysis::faces_integrated();
  const std::size_t boxed = mitcad::analysis::faces_boxed();
  const std::clock_t worked = std::clock();
  const auto start = std::chrono::steady_clock::now();
  asked.answer = std::string(document.query(R"({"query": "properties"})"));
  const double ms = since(start);
  const double processor = 1000.0 * static_cast<double>(std::clock() - worked) / CLOCKS_PER_SEC;
  asked.integrated = mitcad::analysis::faces_integrated() - integrated;
  asked.boxed = mitcad::analysis::faces_boxed() - boxed;
  std::printf("  %-40s %9.1f ms (%.1f ms of the processors), %zu faces integrated, %zu faces boxed\n", what, ms,
              processor, asked.integrated, asked.boxed);
  std::fflush(stdout);
  return asked;
}

// Five sub-assemblies of `parts` parts, each a component of its own with a
// body of its own, steel; `faces` gets how many faces the bodies have.
rust::Box<mitcad::Document> assembly(Bodies& bodies, int parts, std::size_t& faces) {
  const auto start = std::chrono::steady_clock::now();
  auto document = mitcad::new_document();
  run(*document, R"({"cmd": "set_component_material", "component": "C0", "material": "steel"})");
  for (int u = 0; u < kUnits; ++u) {
    const std::string unit = "Unit" + std::to_string(u);
    run(*document, R"({"cmd": "activate_component", "component": "C0"})");
    run(*document, R"({"cmd": "create_component", "name": ")" + unit + R"(", "transform": )" +
                       place(0.0, 100.0 * u, 0.0) + "}");
    for (int p = 0; p < parts; ++p) {
      run(*document, R"({"cmd": "activate_component", "component": ")" + unit + R"("})");
      run(*document, R"({"cmd": "create_component", "name": ")" + unit + "Part" + std::to_string(p) +
                         R"(", "transform": )" + place(60.0 * p, 0.0, 0.0) + "}");
      const auto body = std::make_shared<Shape>(bodies.next(p % 2));
      faces += static_cast<std::size_t>(body->face_count());
      auto list = mitcad::bridge::new_shape_list();
      list->push(body);
      try {
        document->add_base_feature(*list, "{}");
      } catch (const rust::Error& error) {
        std::fprintf(stderr, "no base feature: %s\n", error.what());
        ++failures;
      }
    }
  }
  run(*document, R"({"cmd": "activate_component", "component": "C0"})");
  std::printf("%d bodies, %zu faces, the design made in %.0f ms\n", kUnits * parts, faces, since(start));
  std::fflush(stdout);
  return document;
}

void distinct(Bodies& bodies, int parts) {
  std::size_t faces = 0;
  auto document = assembly(bodies, parts, faces);
  const Asked first = ask(*document, "distinct, moved: first query");
  CHECK(count_of(first.answer, "\"path\":\"") == static_cast<std::size_t>(kUnits * parts));
  CHECK(first.integrated == faces);
  CHECK(first.boxed > 0 && first.boxed <= faces / 2);
  const Asked again = ask(*document, "distinct, moved: asked again");
  CHECK(again.integrated == 0 && again.boxed == 0 && again.answer == first.answer);
  for (int u = 0; u < kUnits; ++u) {
    run(*document, R"({"cmd": "set_occurrence_transform", "occurrence": "Unit)" + std::to_string(u) +
                       R"(:1", "transform": )" + place(0.0, 100.0 * u, 0.0, 0.3 + 0.2 * u) + "}");
  }
  const Asked turned = ask(*document, "distinct, turned: first query");
  CHECK(turned.integrated == 0 && turned.boxed > 0 && turned.boxed <= faces / 2);
  const Asked turned_again = ask(*document, "distinct, turned: asked again");
  CHECK(turned_again.integrated == 0 && turned_again.boxed == 0 && turned_again.answer == turned.answer);
}

void repeated(Bodies& bodies, int parts) {
  const std::array<double, 5> angles{0.0, 0.0, 0.0, 0.4, 1.1};
  std::size_t faces = 0;
  auto document = assembly(bodies, parts, faces);
  for (int u = 0; u < kUnits; ++u) {
    for (std::size_t k = 1; k < angles.size(); ++k) {
      run(*document, R"({"cmd": "copy_occurrence", "occurrence": "Unit)" + std::to_string(u) +
                         R"(:1", "transform": )" +
                         place(1000.0 * static_cast<double>(k), 100.0 * u, 0.0, angles[k]) + "}");
    }
  }
  const Asked first = ask(*document, "repeated: first query");
  CHECK(count_of(first.answer, "\"path\":\"") == angles.size() * static_cast<std::size_t>(kUnits * parts));
  CHECK(first.integrated == faces);
  CHECK(first.boxed > 0 && first.boxed <= 3 * faces / 2);
  const Asked again = ask(*document, "repeated: asked again");
  CHECK(again.integrated == 0 && again.boxed == 0 && again.answer == first.answer);
}

} // namespace

MITCAD_BUNDLED_TEST(physical_properties_heavy) {
  std::printf("%u threads\n", std::thread::hardware_concurrency());
  Bodies bodies;
  CHECK(bodies.made());
  if (bodies.made()) {
    time_steps(bodies);
    repeated(bodies, 10);
    distinct(bodies, 20);
  }
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::puts("physical_properties_heavy passed");
  return 0;
}
