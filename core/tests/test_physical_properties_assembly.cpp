// SPDX-License-Identifier: MIT
// Physical Properties of a nested assembly (mitcad#8051, GitHub #2108:
// minutes for about 250 parts in several sub-assemblies) through the model
// and the real kernel.
//
// Five sub-assemblies of ten different parts each (blocks, rods, balls and
// blocks with a hole, every other one turned in its sub-assembly), each
// placed five times: moved three times, turned twice. That is 50 different
// bodies in 250 places. The `properties` query integrates each body once,
// boxes it once for each way it is turned and nothing again when it is
// asked again; its totals and its box are those of measuring every body on
// its own and boxing a moved copy at every place, as the query did before.
// The passes over the geometry are counted. The times of both ways are
// printed for a reader and checked nowhere.

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <memory>
#include <string>
#include <vector>

#include "mitcad/analysis/common.hpp"
#include "mitcad/analysis/properties.hpp"
#include "mitcad/analysis/trimmed_box.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

using mitcad::geometry::Affine;
using mitcad::geometry::Shape;

constexpr int kAssemblies = 5;
constexpr int kParts = 10;
constexpr int kPlaces = 5;
constexpr double kSteel = 7.85; // g/cm3

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_physical_properties_assembly.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool close_to(double a, double b, double tolerance = 1e-9) {
  return std::abs(a - b) <= tolerance * std::max(1.0, std::abs(b));
}

// Runs a command; returns its JSON result (empty when it threw).
std::string run(mitcad::Document& document, const std::string& json) {
  try {
    const std::string result(document.command(json));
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

// A turn by `angle` about an axis of the design (1: Y, 2: Z), then a move.
struct Place {
  int axis = 2;
  double angle = 0.0;
  std::array<double, 3> move{};

  std::string json() const {
    return R"({"translation": [)" + number(move[0]) + ", " + number(move[1]) + ", " + number(move[2]) +
           R"(], "rotation": {"axis": )" + (axis == 1 ? "[0, 1, 0]" : "[0, 0, 1]") + R"(, "angle": )" +
           number(angle) + "}}";
  }

  Affine map() const {
    const double c = std::cos(angle);
    const double s = std::sin(angle);
    Affine map;
    if (axis == 1) {
      map.linear = {{{c, 0.0, s}, {0.0, 1.0, 0.0}, {-s, 0.0, c}}};
    } else {
      map.linear = {{{c, -s, 0.0}, {s, c, 0.0}, {0.0, 0.0, 1.0}}};
    }
    map.translation = move;
    return map;
  }
};

// `inner`, then `outer`.
Affine after(const Affine& outer, const Affine& inner) {
  Affine map;
  for (std::size_t i = 0; i < 3; ++i) {
    map.translation[i] = outer.translation[i];
    for (std::size_t j = 0; j < 3; ++j) {
      map.translation[i] += outer.linear[i][j] * inner.translation[j];
      map.linear[i][j] = 0.0;
      for (std::size_t k = 0; k < 3; ++k) {
        map.linear[i][j] += outer.linear[i][k] * inner.linear[k][j];
      }
    }
  }
  return map;
}

Place part_place(int part) {
  Place place;
  place.axis = 1;
  place.angle = part % 2 == 0 ? 0.0 : 0.2 + 0.1 * part;
  place.move = {60.0 * part, 0.0, 0.0};
  return place;
}

Place assembly_place(int assembly, int place) {
  const std::array<double, kPlaces> angles{0.0, 0.0, 0.0, 0.4, 1.1};
  Place found;
  found.angle = angles[static_cast<std::size_t>(place)];
  found.move = {1000.0 * place, 100.0 * assembly, 10.0 * place};
  return found;
}

std::string feature(const std::string& def) { return R"({"cmd": "add_feature", "def": {)" + def + "}}"; }

// The assembly, steel throughout; `bodies` gets the parts' bodies.
rust::Box<mitcad::Document> assembly(std::vector<std::string>& bodies) {
  auto document = mitcad::new_document();
  run(*document, R"({"cmd": "add_parameter", "name": "Reach", "expression": "20 mm"})");
  run(*document, R"({"cmd": "set_component_material", "component": "C0", "material": "steel"})");
  int next = 1; // the next feature
  for (int a = 0; a < kAssemblies; ++a) {
    const std::string name = "Unit" + std::to_string(a);
    run(*document, R"({"cmd": "activate_component", "component": "C0"})");
    run(*document, R"({"cmd": "create_component", "name": ")" + name + R"(", "transform": )" +
                       assembly_place(a, 0).json() + "}");
    for (int p = 0; p < kParts; ++p) {
      const double size = 20.0 + p + 0.5 * a;
      run(*document, R"({"cmd": "activate_component", "component": ")" + name + R"("})");
      run(*document, R"({"cmd": "create_component", "name": ")" + name + "Part" + std::to_string(p) +
                         R"(", "transform": )" + part_place(p).json() + "}");
      const std::string body = "F" + std::to_string(next);
      const auto block = [&](const std::string& length) {
        run(*document, feature(R"("type": "box", "plane": "xy", "corner": [0, 0], "length": )" + length +
                               R"(, "width": )" + number(size + 7.0) + R"(, "height": 9, "operation": "new_body")"));
        ++next;
      };
      const auto rod = [&](double diameter, double height) {
        run(*document, feature(R"("type": "cylinder", "plane": "xy", "center": [8, 9], "diameter": )" +
                               number(diameter) + R"(, "height": )" + number(height) +
                               R"(, "operation": "new_body")"));
        ++next;
      };
      if (p % 4 == 0) {
        block(a == 0 && p == 0 ? R"("Reach")" : number(size));
      } else if (p % 4 == 1) {
        rod(size, 2.0 * size);
      } else if (p % 4 == 2) {
        run(*document, feature(R"("type": "sphere", "plane": "xy", "center": [0, 0], "diameter": )" + number(size) +
                               R"(, "operation": "new_body")"));
        ++next;
      } else {
        block(number(size));
        const std::string pin = "F" + std::to_string(next);
        rod(6.0, 30.0);
        run(*document, feature(R"("type": "combine", "target": ")" + body + R"(.b0", "tools": [")" + pin +
                               R"(.b0"], "operation": "cut")"));
        ++next;
      }
      bodies.push_back(body + ".b0");
    }
  }
  run(*document, R"({"cmd": "activate_component", "component": "C0"})");
  for (int a = 0; a < kAssemblies; ++a) {
    for (int place = 1; place < kPlaces; ++place) {
      run(*document, R"({"cmd": "copy_occurrence", "occurrence": "Unit)" + std::to_string(a) +
                         R"(:1", "transform": )" + assembly_place(a, place).json() + "}");
    }
  }
  return document;
}

// The numbers of `key` in the query's total, however they are nested.
std::vector<double> total(const std::string& answer, const std::string& key) {
  const std::size_t from = answer.find(R"("total":{)");
  const std::size_t at = from == std::string::npos ? from : answer.find("\"" + key + "\":", from);
  std::vector<double> found;
  if (at == std::string::npos) {
    std::fprintf(stderr, "no %s in the total\n", key.c_str());
    ++failures;
    found.assign(9, 0.0);
    return found;
  }
  const char* next = answer.c_str() + at + key.size() + 3;
  int depth = 0;
  do {
    if (*next == '[') {
      ++depth;
      ++next;
    } else if (*next == ']') {
      --depth;
      ++next;
    } else if (*next == ',') {
      ++next;
    } else {
      char* end = nullptr;
      found.push_back(std::strtod(next, &end));
      if (end == next) {
        break;
      }
      next = end;
    }
  } while (depth > 0);
  found.resize(std::max<std::size_t>(found.size(), 9), 0.0);
  return found;
}

// One `properties` query over the whole design, with what it cost.
struct Asked {
  std::string answer;
  std::size_t integrated = 0;
  std::size_t boxed = 0;
  double ms = 0.0;
};

double since(std::chrono::steady_clock::time_point start) {
  return std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - start).count();
}

Asked ask(const mitcad::Document& document, const char* what) {
  Asked asked;
  const std::size_t integrated = mitcad::analysis::faces_integrated();
  const std::size_t boxed = mitcad::analysis::faces_boxed();
  const auto start = std::chrono::steady_clock::now();
  asked.answer = std::string(document.query(R"({"query": "properties"})"));
  asked.ms = since(start);
  asked.integrated = mitcad::analysis::faces_integrated() - integrated;
  asked.boxed = mitcad::analysis::faces_boxed() - boxed;
  std::printf("%s: %.1f ms, %zu faces integrated, %zu faces boxed\n", what, asked.ms, asked.integrated, asked.boxed);
  return asked;
}

void nested_assembly() {
  std::vector<std::string> uids;
  auto document = assembly(uids);
  CHECK(uids.size() == static_cast<std::size_t>(kAssemblies * kParts));
  std::vector<std::shared_ptr<Shape>> bodies;
  std::size_t faces = 0;
  for (const std::string& uid : uids) {
    bodies.push_back(document->body_shape(uid));
    CHECK(bodies.back() != nullptr);
    if (!bodies.back()) {
      return;
    }
    faces += static_cast<std::size_t>(bodies.back()->face_count());
  }

  // First opened: every body integrated once and boxed at most once for each
  // way it is turned (not turned, 0.4 and 1.1 radians).
  const Asked first = ask(*document, "first query");
  CHECK(total(first.answer, "faces")[0] == static_cast<double>(faces * kPlaces));
  CHECK(first.integrated == faces);
  CHECK(first.boxed > 0 && first.boxed <= 3 * faces);
  // Opened again: nothing measured, the same answer.
  const Asked again = ask(*document, "asked again");
  CHECK(again.integrated == 0 && again.boxed == 0 && again.answer == first.answer);

  // The way before: each body measured on its own, and at every place a
  // moved copy boxed (each a Shape of its own, which remembers nothing).
  // One run of a debug build printed 61.7 ms for the boxes of the moved copies
  // and 32.0 ms for those of the places, 11.3 ms for the integrals, 77.0 ms for
  // the first query and 25.3 ms for the second. Only the counts are checked:
  // the bodies are simple, so these times say nothing of heavy faces.
  double mass = 0.0;
  double volume = 0.0;
  std::array<double, 3> moment{};
  std::array<double, kAssemblies> assembly_mass{};
  double integrals_ms = 0.0;
  double boxes_ms = 0.0;
  double placed_ms = 0.0;
  std::array<double, 3> low{1e100, 1e100, 1e100};
  std::array<double, 3> high{-1e100, -1e100, -1e100};
  for (int a = 0; a < kAssemblies; ++a) {
    for (int p = 0; p < kParts; ++p) {
      const Shape& body = *bodies[static_cast<std::size_t>(a * kParts + p)];
      auto start = std::chrono::steady_clock::now();
      const auto own = mitcad::analysis::BodyIntegrals(body.occt()).properties(kSteel);
      integrals_ms += since(start);
      assembly_mass[static_cast<std::size_t>(a)] += own.mass;
      const Shape fresh(body.occt());
      for (int k = 0; k < kPlaces; ++k) {
        const Affine map = after(assembly_place(a, k).map(), part_place(p).map());
        start = std::chrono::steady_clock::now();
        const auto box = mitcad::geometry::bounding_box(*mitcad::geometry::move_shape(body, map));
        boxes_ms += since(start);
        start = std::chrono::steady_clock::now();
        mitcad::geometry::placed_bounding_box(fresh, map);
        placed_ms += since(start);
        mass += own.mass;
        volume += own.volume;
        const std::array<double, 3> c{own.center_of_mass.x, own.center_of_mass.y, own.center_of_mass.z};
        for (std::size_t i = 0; i < 3; ++i) {
          const double at = map.translation[i] + map.linear[i][0] * c[0] + map.linear[i][1] * c[1] +
                            map.linear[i][2] * c[2];
          moment[i] += own.mass * at;
          low[i] = std::min(low[i], box.min.Coord(static_cast<int>(i) + 1));
          high[i] = std::max(high[i], box.max.Coord(static_cast<int>(i) + 1));
        }
      }
    }
  }
  std::printf("%d places of %zu bodies: integrals %.1f ms; boxes of moved copies %.1f ms, of the places %.1f ms\n",
              kAssemblies * kParts * kPlaces, bodies.size(), integrals_ms, boxes_ms, placed_ms);
  CHECK(close_to(total(first.answer, "mass")[0], mass) && close_to(total(first.answer, "volume")[0], volume));
  const std::vector<double> center = total(first.answer, "center_of_mass");
  const std::vector<double> max = total(first.answer, "max");
  const std::vector<double> min = total(first.answer, "min");
  for (std::size_t i = 0; i < 3; ++i) {
    CHECK(close_to(center[i], moment[i] / mass, 1e-8));
    CHECK(std::abs(min[i] - low[i]) <= 1e-6 && std::abs(max[i] - high[i]) <= 1e-6);
  }

  // A mass override and its restore, after which the window opens again,
  // measure nothing.
  run(*document, R"({"cmd": "override_mass_properties", "component": "Unit1", "mass": 2.0})");
  const Asked overridden = ask(*document, "after an override");
  CHECK(overridden.integrated == 0 && overridden.boxed == 0);
  CHECK(close_to(total(overridden.answer, "mass")[0], mass + kPlaces * (2.0 - assembly_mass[1])));
  run(*document, R"({"cmd": "restore_mass_properties", "component": "Unit1"})");
  const Asked restored = ask(*document, "after its restore");
  CHECK(restored.integrated == 0 && restored.boxed == 0 && restored.answer == first.answer);

  // An occurrence moved, then turned: its bodies' boxes alone are new.
  run(*document, R"({"cmd": "set_occurrence_transform", "occurrence": "Unit2:1",)"
                 R"( "transform": {"translation": [0, 200, 5000]}})");
  const Asked moved = ask(*document, "after a move");
  CHECK(moved.integrated == 0 && moved.boxed == 0);
  CHECK(total(moved.answer, "center_of_mass")[2] > center[2] + 1.0 && total(moved.answer, "max")[2] > 5000.0);
  run(*document, R"({"cmd": "set_occurrence_transform", "occurrence": "Unit2:1", "transform": {)"
                 R"("translation": [0, 200, 5000], "rotation": {"axis": [1, 0, 0], "angle": 0.7}}})");
  const Asked turned = ask(*document, "after a turn");
  CHECK(turned.integrated == 0 && turned.boxed > 0 && turned.boxed <= faces / 2);

  // Another material: other masses, nothing integrated.
  run(*document, R"({"cmd": "set_component_material", "component": "Unit3", "material": "aluminum"})");
  const Asked lighter = ask(*document, "after a material");
  CHECK(lighter.integrated == 0 && lighter.boxed == 0);
  CHECK(total(lighter.answer, "mass")[0] < mass - 1e-3);

  // The first block twice as long: it alone is integrated again.
  run(*document, R"({"cmd": "set_parameter", "name": "Reach", "expression": "40 mm"})");
  const Asked longer = ask(*document, "after an edit");
  CHECK(longer.integrated == 6 && longer.boxed <= 18);
  CHECK(close_to(total(longer.answer, "volume")[0], volume + kPlaces * 20.0 * 27.0 * 9.0));
}

} // namespace

MITCAD_BUNDLED_TEST(physical_properties_assembly) {
  nested_assembly();
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::puts("physical_properties_assembly passed");
  return 0;
}
