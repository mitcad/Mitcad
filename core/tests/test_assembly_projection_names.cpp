// SPDX-License-Identifier: MIT
// Assembly projections with the real kernel (mitcad#3557, a follow-up of
// mitcad#3496): the name an assembly projection records for the picked
// geometry is the assembly's name of the same geometry.
//
// part.mitcad is a 10 mm cube; holder.mitcad holds a 40 x 40 x 5 plate
// with a 6 mm hole at (30, 30) in its component Plate and links the part
// on it at z = 5, all in one folder. The part, edited in place, sees the
// plate as a moved copy read again with names of its own. It projects
// with Link to Assembly the plate's top face (in the part's XY plane, with
// the hole in it), the hole's top edge and the plate's corner vertex at
// (40, 40); each record's source must resolve in
// the holder's plate to exactly one face, edge or vertex, at the place the
// picked one has moved by the part's placement (z + 5), and none may be a
// name of the copy. That the names are found by geometry rather than by
// the order the kernel lists faces and edges in is shown with the mock
// kernel in core/model-tests/api/src/assembly_projection_3557_tests.rs.

#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <filesystem>
#include <fstream>
#include <memory>
#include <sstream>
#include <string>
#include <system_error>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_assembly_projection_names.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// How near two places must be (mm).
constexpr double kNear = 1.0e-6;

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

// Runs a command; returns its JSON result (empty when it threw).
std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

std::string json_text(const std::string& text) {
  std::string out = "\"";
  for (char c : text) {
    if (c == '"' || c == '\\') {
      out += '\\';
    }
    out += c;
  }
  return out + "\"";
}

// A small JSON reader for the model's answers.
struct Json {
  enum class Kind { Null, Bool, Number, String, Array, Object };
  Kind kind = Kind::Null;
  double number = 0.0;
  std::string text;
  std::vector<Json> items;
  std::vector<std::pair<std::string, Json>> members;

  const Json* get(const std::string& key) const {
    for (const auto& member : members) {
      if (member.first == key) {
        return &member.second;
      }
    }
    return nullptr;
  }

  // The text of a member that is a string; empty otherwise.
  std::string text_of(const std::string& key) const {
    const Json* member = get(key);
    return member != nullptr && member->kind == Kind::String ? member->text : std::string();
  }
};

class JsonReader {
public:
  explicit JsonReader(const std::string& text) : m_text(text) {}

  // False, with the place, for a text that is no JSON value.
  bool read(Json& value) {
    const bool ok = parse(value);
    skip();
    if (!ok || m_at != m_text.size()) {
      std::fprintf(stderr, "no JSON at %zu: %s\n", m_at, m_text.c_str());
      return false;
    }
    return true;
  }

private:
  void skip() {
    while (m_at < m_text.size() &&
           (m_text[m_at] == ' ' || m_text[m_at] == '\n' || m_text[m_at] == '\r' || m_text[m_at] == '\t')) {
      ++m_at;
    }
  }

  bool take(char c) {
    skip();
    if (m_at < m_text.size() && m_text[m_at] == c) {
      ++m_at;
      return true;
    }
    return false;
  }

  bool word(const char* w, Json& value, Json::Kind kind) {
    const std::string text(w);
    if (m_text.compare(m_at, text.size(), text) != 0) {
      return false;
    }
    m_at += text.size();
    value.kind = kind;
    value.number = text == "true" ? 1.0 : 0.0;
    return true;
  }

  bool read_string(std::string& out) {
    if (!take('"')) {
      return false;
    }
    while (m_at < m_text.size()) {
      const char c = m_text[m_at++];
      if (c == '"') {
        return true;
      }
      if (c != '\\') {
        out += c;
        continue;
      }
      if (m_at >= m_text.size()) {
        return false;
      }
      const char e = m_text[m_at++];
      switch (e) {
      case 'n': out += '\n'; break;
      case 't': out += '\t'; break;
      case 'r': out += '\r'; break;
      case 'b': out += '\b'; break;
      case 'f': out += '\f'; break;
      case 'u':
        // Names and ids here are ASCII; another character stands as '?'.
        m_at += 4;
        out += '?';
        break;
      default: out += e; break;
      }
    }
    return false;
  }

  bool parse(Json& value) {
    skip();
    if (m_at >= m_text.size()) {
      return false;
    }
    const char c = m_text[m_at];
    if (c == '{') {
      ++m_at;
      value.kind = Json::Kind::Object;
      if (take('}')) {
        return true;
      }
      do {
        std::string key;
        Json member;
        if (!read_string(key) || !take(':') || !parse(member)) {
          return false;
        }
        value.members.emplace_back(std::move(key), std::move(member));
      } while (take(','));
      return take('}');
    }
    if (c == '[') {
      ++m_at;
      value.kind = Json::Kind::Array;
      if (take(']')) {
        return true;
      }
      do {
        Json item;
        if (!parse(item)) {
          return false;
        }
        value.items.push_back(std::move(item));
      } while (take(','));
      return take(']');
    }
    if (c == '"') {
      value.kind = Json::Kind::String;
      return read_string(value.text);
    }
    if (c == 't') {
      return word("true", value, Json::Kind::Bool);
    }
    if (c == 'f') {
      return word("false", value, Json::Kind::Bool);
    }
    if (c == 'n') {
      return word("null", value, Json::Kind::Null);
    }
    std::size_t used = 0;
    try {
      value.number = std::stod(m_text.substr(m_at), &used);
    } catch (const std::exception&) {
      return false;
    }
    m_at += used;
    value.kind = Json::Kind::Number;
    return true;
  }

  const std::string& m_text;
  std::size_t m_at = 0;
};

Json parsed(const std::string& text) {
  Json value;
  CHECK(JsonReader(text).read(value));
  return value;
}

struct Point {
  double x;
  double y;
  double z;
};

// The middle of a face's or an edge's bounding box.
Point centre(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return {(x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0};
}

Point point_of(const TopoDS_Shape& vertex) {
  const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(vertex));
  return {p.X(), p.Y(), p.Z()};
}

bool same(const Point& a, const Point& b) {
  return std::abs(a.x - b.x) <= kNear && std::abs(a.y - b.y) <= kNear && std::abs(a.z - b.z) <= kNear;
}

// The place in the holder of a place in the part: the part sits at z = 5.
Point in_holder(const Point& p) { return {p.x, p.y, p.z + 5.0}; }

std::string read_file(const std::filesystem::path& file) {
  std::ifstream in(file, std::ios::binary);
  std::ostringstream text;
  text << in.rdbuf();
  return text.str();
}

// A design read as the application opens it: its links followed from its
// folder, computed.
rust::Box<mitcad::Document> opened(const std::filesystem::path& file) {
  rust::Box<mitcad::Document> document = mitcad::load_document_at(read_file(file), file.string());
  run(*document, R"({"cmd": "update_links", "base": )" + json_text(file.parent_path().generic_string()) + "}");
  run(*document, R"({"cmd": "recompute"})");
  return document;
}

// What the part picks of the plate's copy: the name there and where it is
// in the part.
struct Picked {
  std::string name;
  Point at;
};

// The plate's top face: the plane at z = 0 in the part (its bottom face,
// of the same kind and size, is at z = -5).
Picked top_face(const mitcad::geometry::Shape& copy) {
  for (int f = 0; f < copy.face_count(); ++f) {
    const BRepAdaptor_Surface surface(TopoDS::Face(copy.face(f)));
    const Point at = centre(copy.face(f));
    if (surface.GetType() == GeomAbs_Plane && std::abs(at.z) <= kNear && !copy.face_names(f).empty()) {
      return {copy.face_names(f).front(), at};
    }
  }
  return {};
}

// The hole's top edge: its circle at z = 0 in the part.
Picked hole_edge(const mitcad::geometry::Shape& copy) {
  for (int e = 0; e < copy.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(copy.edge(e));
    const Point at = centre(copy.edge(e));
    if (curve.GetType() == GeomAbs_Circle && std::abs(at.z) <= kNear && !copy.edge_name(e).empty()) {
      return {copy.edge_name(e), at};
    }
  }
  return {};
}

// The plate's corner at (40, 40, 0) in the part.
Picked corner(const mitcad::geometry::Shape& copy) {
  for (int v = 0; v < copy.vertex_count(); ++v) {
    const Point at = point_of(copy.vertex(v));
    if (same(at, {40.0, 40.0, 0.0}) && !copy.vertex_name(v).empty()) {
      return {copy.vertex_name(v), at};
    }
  }
  return {};
}

void names() {
  const std::filesystem::path dir =
      std::filesystem::temp_directory_path() /
      ("mitcad-assembly-projection-names-" +
       std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
  std::filesystem::create_directories(dir);
  const std::filesystem::path part_file = dir / "part.mitcad";
  const std::filesystem::path holder_file = dir / "holder.mitcad";

  std::string component;
  {
    rust::Box<mitcad::Document> part = mitcad::new_document();
    run(*part, R"({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,)"
               R"( "width": 10, "height": 10, "operation": "new_body"}})");
    part->save_design(part_file.string(), "single");
  }
  {
    rust::Box<mitcad::Document> holder = mitcad::new_document();
    run(*holder, R"({"cmd": "create_component", "name": "Plate"})");
    run(*holder, R"({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 40,)"
                 R"( "width": 40, "height": 5, "operation": "new_body"}})");
    run(*holder, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [30, 30],)"
                 R"( "diameter": 6, "height": 20, "symmetric": true, "operation": "new_body"}})");
    run(*holder, R"({"cmd": "add_feature", "def": {"type": "combine", "target": "F1.b0", "tools": ["F2.b0"],)"
                 R"( "operation": "cut"}})");
    run(*holder, R"({"cmd": "activate_component", "component": "C0"})");
    const std::string inserted =
        run(*holder, R"({"cmd": "insert_component", "link": true, "path": )" + json_text(part_file.generic_string()) +
                         R"(, "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 5]]})");
    // The part's component in the holder.
    component = parsed(inserted).text_of("component");
    holder->save_design(holder_file.string(), "single");
  }

  rust::Box<mitcad::Document> holder = opened(holder_file);
  rust::Box<mitcad::Document> part = opened(part_file);
  CHECK(!component.empty());

  Json begun;
  try {
    begun = parsed(std::string(mitcad::begin_edit_in_place(
        *part, *holder,
        R"({"component": )" + json_text(component) + R"(, "holder": "holder.mitcad", "path": )" +
            json_text(holder_file.generic_string()) + "}")));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "begin_edit_in_place failed: %s\n", error.what());
    ++failures;
    return;
  }
  const Json* bodies = begun.get("bodies");
  CHECK(bodies != nullptr && bodies->items.size() == 1);
  if (bodies == nullptr || bodies->items.empty()) {
    return;
  }
  const std::string body = bodies->items.front().text;
  const std::string feature = begun.text_of("feature");
  const std::string occurrence = begun.text_of("occurrence");
  const auto copy = part->body_shape(body);
  CHECK(copy != nullptr);
  if (!copy) {
    return;
  }
  const std::vector<Picked> picks = {top_face(*copy), hole_edge(*copy), corner(*copy)};
  for (const Picked& pick : picks) {
    std::printf("picked %s at (%.6f, %.6f, %.6f)\n", pick.name.c_str(), pick.at.x, pick.at.y, pick.at.z);
    CHECK(!pick.name.empty());
    // The copy's own names: of the feature that shows the assembly.
    CHECK(contains(pick.name, feature + ":"));
  }

  const Json made = parsed(run(*part, R"({"cmd": "sketch.create"})"));
  const std::string sketch = made.text_of("uid");
  CHECK(!sketch.empty());
  for (const Picked& pick : picks) {
    const std::string projected =
        run(*part, R"({"cmd": "sketch.project", "sketch": )" + json_text(sketch) + R"(, "source": )" +
                       json_text(pick.name) + R"(, "body": )" + json_text(body) +
                       R"(, "linked": true, "assembly_link": true, "occurrence": )" + json_text(occurrence) + "}");
    CHECK(contains(projected, R"("assembly_projections":1)"));
  }

  // Each record names the holder's face, edge or vertex at the place the
  // picked one is in the holder.
  const Json answer = parsed(std::string(part->query(R"({"query": "sketch", "uid": )" + json_text(sketch) + "}")));
  const Json* records = answer.get("assembly_projections");
  CHECK(records != nullptr && records->items.size() == picks.size());
  const auto plate = holder->body_shape("F1.b0");
  CHECK(plate != nullptr);
  if (records == nullptr || records->items.size() != picks.size() || !plate) {
    return;
  }
  for (std::size_t i = 0; i < picks.size(); ++i) {
    const std::string source = records->items[i].text_of("source");
    const Point wanted = in_holder(picks[i].at);
    std::printf("recorded %s for %s\n", source.c_str(), picks[i].name.c_str());
    CHECK(!source.empty() && source != picks[i].name);
    std::vector<Point> found;
    if (i == 0) {
      for (int f : plate->find_faces(source)) {
        found.push_back(centre(plate->face(f)));
      }
    } else if (i == 1) {
      for (int e : plate->find_edges(source)) {
        found.push_back(centre(plate->edge(e)));
      }
    } else {
      for (int v : plate->find_vertices(source)) {
        found.push_back(point_of(plate->vertex(v)));
      }
    }
    CHECK(found.size() == 1);
    for (const Point& at : found) {
      std::printf("  in the holder at (%.6f, %.6f, %.6f), wanted (%.6f, %.6f, %.6f)\n", at.x, at.y, at.z, wanted.x,
                  wanted.y, wanted.z);
      CHECK(same(at, wanted));
    }
  }
  std::error_code ignored;
  std::filesystem::remove_all(dir, ignored);
}

} // namespace

MITCAD_BUNDLED_TEST(assembly_projection_names) {
  names();
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("assembly_projection_names passed\n");
  return 0;
}
