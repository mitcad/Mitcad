// SPDX-License-Identifier: MIT
// Painted faces of a linked design (mitcad#2926, mitcad#2940) through the
// model and the real kernel.
//
// A source design of two bodies, each a box with a hole: a 40 x 30 x 10 mm
// box with a 10 mm hole and a 30 x 30 x 20 mm box with an 8 mm hole. Faces
// painted there: the first box's hole and top, the second's hole and the
// side at x = 90. The design is inserted into an empty design, linked; each
// painted face must show its appearance on the same face of the linked
// body, found by its geometry (its bounding box's centre), and no other
// face may have one. Parts (one ctest each):
//   linked: a plain link (the bodies in a base feature, faces numbered);
//   options: linked with options (a derived part, its faces named after
//     the source's);
//   tree: the second box in a component of the source, linked with its
//     components.

#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <filesystem>
#include <string>
#include <system_error>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopoDS.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_linked_face_looks.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// How near two face centres must be (mm).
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

std::string quoted(const std::string& text) {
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

// The middle of a face's bounding box.
Point centre(const TopoDS_Shape& face) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return {(x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0};
}

bool same(const Point& a, const Point& b) {
  return std::abs(a.x - b.x) <= kNear && std::abs(a.y - b.y) <= kNear && std::abs(a.z - b.z) <= kNear;
}

// A face that shows an appearance of its own: where it is and the
// appearance's id.
struct Painted {
  Point at;
  std::string appearance;
};

void ran(const char* what, const std::string& result) {
  if (contains(result, R"("error":)") && !contains(result, R"("error":null)")) {
    std::fprintf(stderr, "%s: %s\n", what, result.c_str());
    ++failures;
  }
}

// A box with a hole through it: the box (`length` x `width` x `height` at
// the corner), a cylinder of `diameter` through it at the box's middle, and
// the cut. The box is the body `<first feature>.b0`.
void holed_box(mitcad::Document& document, int first, double x, double length, double width, double height,
               double diameter) {
  ran("a box", run(document, R"({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [)" +
                                 std::to_string(x) + R"(, 0], "length": )" + std::to_string(length) +
                                 R"(, "width": )" + std::to_string(width) + R"(, "height": )" +
                                 std::to_string(height) + R"(, "operation": "new_body"}})"));
  ran("a pin", run(document, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [)" +
                                 std::to_string(x + length / 2.0) + ", " + std::to_string(width / 2.0) +
                                 R"(], "diameter": )" + std::to_string(diameter) + R"(, "height": )" +
                                 std::to_string(4.0 * height) + R"(, "symmetric": true, "operation": "new_body"}})"));
  const std::string box = "F" + std::to_string(first) + ".b0";
  const std::string pin = "F" + std::to_string(first + 1) + ".b0";
  ran("the hole", run(document, R"({"cmd": "add_feature", "def": {"type": "combine", "target": ")" + box +
                                    R"(", "tools": [")" + pin + R"("], "operation": "cut"}})"));
}

// The face of `body` that `pick` chooses (by its surface and centre).
template <class Pick>
int face_of(const mitcad::geometry::Shape& body, Pick pick) {
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(TopoDS::Face(body.face(f)));
    if (pick(surface.GetType(), centre(body.face(f)))) {
      return f;
    }
  }
  return -1;
}

// Paints the face `pick` chooses of `body` in `appearance`; adds it to
// `painted`.
template <class Pick>
void paint(mitcad::Document& document, const std::string& body, const std::string& appearance, Pick pick,
           std::vector<Painted>& painted) {
  const auto shape = document.body_shape(body);
  CHECK(shape != nullptr);
  if (!shape) {
    return;
  }
  const int f = face_of(*shape, pick);
  const bool named = f >= 0 && !shape->face_names(f).empty();
  CHECK(named);
  if (!named) {
    return;
  }
  ran("the paint", run(document, R"({"cmd": "set_face_appearance", "uid": ")" + body + R"(", "faces": [)" +
                                     quoted(shape->face_names(f).front()) + R"(], "appearance": ")" + appearance +
                                     R"("})"));
  painted.push_back({centre(shape->face(f)), appearance});
}

// The source design, saved as `file`; with `tree`, the second box in the
// component Part. Returns its painted faces.
std::vector<Painted> source(const std::filesystem::path& file, bool tree) {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  // A parameter, so that it can be linked with options.
  ran("Depth", run(*document, R"({"cmd": "add_parameter", "name": "Depth", "expression": "5 mm"})"));
  holed_box(*document, 1, 0.0, 40.0, 30.0, 10.0, 10.0); // F1 to F3, the body F1.b0
  if (tree) {
    ran("Part", run(*document, R"({"cmd": "create_component", "name": "Part"})"));
  }
  holed_box(*document, 4, 60.0, 30.0, 30.0, 20.0, 8.0); // F4 to F6, the body F4.b0
  if (tree) {
    ran("the root", run(*document, R"({"cmd": "activate_component", "component": "C0"})"));
  }
  ran("blue", run(*document, R"({"cmd": "create_appearance", "id": "test_blue", "name": "Test blue",)"
                             R"( "base_color": [0.1, 0.2, 0.8]})"));
  ran("green", run(*document, R"({"cmd": "create_appearance", "id": "test_green", "name": "Test green",)"
                              R"( "base_color": [0.1, 0.7, 0.2]})"));
  std::vector<Painted> painted;
  const auto cylinder = [](GeomAbs_SurfaceType type, const Point&) { return type == GeomAbs_Cylinder; };
  paint(*document, "F1.b0", "test_blue", cylinder, painted);
  paint(*document, "F1.b0", "test_green",
        [](GeomAbs_SurfaceType type, const Point& at) {
          return type == GeomAbs_Plane && std::abs(at.z - 10.0) <= kNear;
        },
        painted);
  paint(*document, "F4.b0", "test_green", cylinder, painted);
  paint(*document, "F4.b0", "test_blue",
        [](GeomAbs_SurfaceType type, const Point& at) {
          return type == GeomAbs_Plane && std::abs(at.x - 90.0) <= kNear;
        },
        painted);
  CHECK(painted.size() == 4);
  const std::string bodies(document->query(R"({"query": "bodies"})"));
  CHECK(!contains(bodies, R"("F2.b0")") && !contains(bodies, R"("F5.b0")"));
  document->save_design(file.string(), "single");
  return painted;
}

// The faces of every body of `document` that show an appearance of their
// own, each found by the names the model gives.
std::vector<Painted> painted_faces(const mitcad::Document& document) {
  std::vector<Painted> found;
  const Json bodies = parsed(std::string(document.query(R"({"query": "bodies"})")));
  for (const Json& body : bodies.items) {
    const Json* uid = body.get("uid");
    const Json* looks = body.get("face_appearances");
    if (uid == nullptr || looks == nullptr) {
      continue;
    }
    const auto shape = document.body_shape(uid->text);
    CHECK(shape != nullptr);
    if (!shape) {
      continue;
    }
    for (const Json& look : looks->items) {
      const Json* appearance = look.get("appearance");
      const Json* faces = look.get("faces");
      CHECK(appearance != nullptr && faces != nullptr && !faces->items.empty());
      if (appearance == nullptr || faces == nullptr) {
        continue;
      }
      for (const Json& name : faces->items) {
        const std::vector<int> matching = shape->matching_faces(name.text);
        CHECK(matching.size() == 1);
        for (int f : matching) {
          const Point at = centre(shape->face(f));
          std::printf("%s %s: %s at (%.6f, %.6f, %.6f)\n", uid->text.c_str(), name.text.c_str(),
                      appearance->text.c_str(), at.x, at.y, at.z);
          found.push_back({at, appearance->text});
        }
      }
    }
  }
  return found;
}

// Links the source into a new design (`extra`: more fields of the
// insert_component command) and checks that the painted faces are where
// they are in the source.
void linked(const char* part, bool tree, const std::string& extra) {
  const std::filesystem::path dir =
      std::filesystem::temp_directory_path() /
      ("mitcad-linked-face-looks-" + std::string(part) + "-" +
       std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
  std::filesystem::create_directories(dir);
  const std::filesystem::path file = dir / "holed-boxes.mitcad";
  const std::vector<Painted> expected = source(file, tree);

  rust::Box<mitcad::Document> holder = mitcad::new_document();
  const std::string inserted = run(*holder, R"({"cmd": "insert_component", "link": true, "path": )" +
                                                quoted(file.generic_string()) + extra + "}");
  CHECK(contains(inserted, R"("component")"));
  run(*holder, R"({"cmd": "recompute"})");
  const std::vector<Painted> found = painted_faces(*holder);
  std::printf("%s: %zu painted faces, %zu in the source\n", part, found.size(), expected.size());
  CHECK(found.size() == expected.size());
  for (const Painted& wanted : expected) {
    int matches = 0;
    for (const Painted& face : found) {
      if (same(face.at, wanted.at) && face.appearance == wanted.appearance) {
        ++matches;
      }
    }
    if (matches != 1) {
      std::fprintf(stderr, "%s: %d faces of %s at (%.6f, %.6f, %.6f)\n", part, matches, wanted.appearance.c_str(),
                   wanted.at.x, wanted.at.y, wanted.at.z);
    }
    CHECK(matches == 1);
  }
  std::error_code ignored;
  std::filesystem::remove_all(dir, ignored);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(linked_face_looks) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (part == "linked") {
    linked("linked", false, "");
  } else if (part == "options") {
    linked("options", false, R"(, "parameters": {"Depth": "8 mm"})");
  } else if (part == "tree") {
    linked("tree", true, "");
  } else {
    std::fprintf(stderr, "usage: linked_face_looks linked|options|tree\n");
    return 2;
  }
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("linked_face_looks %s passed\n", part.c_str());
  return 0;
}
