// SPDX-License-Identifier: MIT
// Recognize Threads (mitcad#5749, cloud report 2185), through the model and
// the real kernel: a part with a modelled thread is exported to STEP and
// imported into a new design, as a supplier's part comes in, and its
// grooves are recognised and converted into a cosmetic thread.
//
// Parts (one ctest each, tests/bundled/test_thread_recognition.cmake):
// - hub: a hub 30 across and 20 high about Z with a bore of 12, and a
//   radial hole of M6x1's minor diameter along X from the bore out through
//   the hub, threaded M6x1 (modelled). Imported: one thread, internal,
//   right-handed, pitch 1, about X, matched to M6x1 and convertible; a
//   size that does not fit is refused with the body as it was. Converted:
//   a Thread Conversion and a cosmetic M6x1, the hole a plain cylinder of
//   the minor diameter (`<conversion>:plain`), no spline face left, the
//   bore and the hub's side kept, and the volume the hub's with the plain
//   hole; the `threads` query lists the cosmetic thread. Its drawing's
//   views draw fewer lines (no helices) and more thin ones (the thread's
//   roots) than before, and the drawing exports without a thread left
//   undrawn. A second drawing's projected view (the hole end on) and
//   section view (through the hole's axis) draw the thread by the
//   convention once: one thin root arc, and root lines none of which lies
//   on another (mitcad#5978); a view whose Thread Symbols is off keeps it
//   off and draws no root. Undo brings the grooves back and redo takes
//   them again; a recompute and the design opened again keep it.
// - shaft: a rod 10 across and 30 long threaded M10x1.5 (modelled) over
//   its whole length: external, M10x1.5, about 30 long; converted, the rod
//   is a plain cylinder of 10 again. Cancelled first when the grooves are
//   replaced and the cosmetic thread is not made yet (mitcad#6473): the
//   design, its Undo and its Redo are as they were.
// - repeated: the hub as a component placed twice: the component's one
//   body has the thread, converted once for both placements.
// - plain: a rod with a plain bore and annular grooves outside and in the
//   bore: no thread.
// - stretch, short_stretch (mitcad#5978): a block's bore of M6x1's minor
//   diameter tapped over 12 of its 20 mm, and over 19.4 (a plain stretch
//   shorter than a turn left): the thread is 12 or 19.4 long, from its end
//   of the bore; converted, the block is plain again and the cosmetic
//   thread covers the thread's span only; one undo takes both back.
// - partial, partial_step (mitcad#6561, GitHub #1917): a rod 10 across
//   threaded M10x1.5 over 12 of its 30 mm, as it was made and through STEP:
//   converted, a plain rod, the cosmetic thread over the 12 mm. run_out: the
//   same with the grooves fading out along a cone.
// - shank8, shank10, shank12, stepped12 (mitcad#6561): 12 mm of M10x1.5
//   beside a shank of 8, 10 and 12, joined to the thread, and of 12 with the
//   thread cut last: the plain face up to the shoulder, which stays.
// - tapped, countersunk, blind, counterbore (mitcad#6561): an M6x1 hole
//   through a block, with a countersink, ending at a floor and in a
//   counterbore.
// - refused (mitcad#6561): a thread whose conversion would take faces of the
//   part with it: the query says it is not convertible and why, the command
//   refuses it with the same reason, and the body stays.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <regex>
#include <string>
#include <system_error>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

namespace fs = std::filesystem;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_thread_recognition.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;
// M6x1's basic minor diameter D1 = D - 1.082532 P.
constexpr double kM6Minor = 4.917468;

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

// The command's answer; the error's text (prefixed "error: ") when the
// model refuses it.
std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    return std::string("error: ") + error.what();
  }
}

// A command that must run without an error.
std::string ran(const char* what, mitcad::Document& document, const std::string& json) {
  const std::string result = run(document, json);
  if (contains(result, "error: ") || !contains(result, R"("error":null)")) {
    std::fprintf(stderr, "%s: %s\n  %.600s\n", what, json.c_str(), result.c_str());
  }
  CHECK(!contains(result, "error: "));
  return result;
}

std::string query(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.query(json));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "query failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

std::string json_path(const fs::path& path) {
  std::string out;
  for (const char c : path.generic_string()) {
    if (c == '"' || c == '\\') {
      out += '\\';
    }
    out += c;
  }
  return "\"" + out + "\"";
}

int count_of(const std::string& text, const std::string& part) {
  int count = 0;
  for (std::size_t at = text.find(part); at != std::string::npos; at = text.find(part, at + part.size())) {
    ++count;
  }
  return count;
}

// The first number written after `"key":`, NaN without one.
double number_of(const std::string& text, const std::string& key) {
  std::smatch found;
  const std::regex pattern("\"" + key + "\":(-?[0-9.]+(?:[eE][-+]?[0-9]+)?)");
  if (std::regex_search(text, found, pattern)) {
    return std::stod(found[1].str());
  }
  return std::nan("");
}

// The first body uid of the `bodies` query.
std::string first_body(mitcad::Document& document) {
  const std::string bodies = query(document, R"({"query": "bodies"})");
  std::smatch found;
  if (std::regex_search(bodies, found, std::regex("\"uid\":\"(F[0-9]+\\.b[0-9]+)\""))) {
    return found[1].str();
  }
  std::fprintf(stderr, "no body: %.400s\n", bodies.c_str());
  ++failures;
  return "F1.b0";
}

struct Faces {
  int splines = 0;           // faces that are neither planes nor quadrics
  int plain = 0;             // faces named `<conversion>:plain`
  double plain_radius = 0.0; // their cylinder's radius (the last one's)
  gp_Dir plain_axis;         // and axis
  std::vector<double> cylinders;
};

Faces faces_of(const mitcad::geometry::Shape& body, const std::string& conversion) {
  Faces out;
  const std::string plain = conversion + ":plain";
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(TopoDS::Face(body.face(f)));
    const GeomAbs_SurfaceType type = surface.GetType();
    if (type != GeomAbs_Plane && type != GeomAbs_Cylinder && type != GeomAbs_Cone && type != GeomAbs_Sphere &&
        type != GeomAbs_Torus) {
      ++out.splines;
    }
    if (type == GeomAbs_Cylinder) {
      out.cylinders.push_back(surface.Cylinder().Radius());
    }
    bool named = false;
    for (const std::string& name : body.face_names(f)) {
      named = named || name == plain || name.rfind(plain + "#", 0) == 0;
    }
    if (named) {
      ++out.plain;
      CHECK(type == GeomAbs_Cylinder);
      if (type == GeomAbs_Cylinder) {
        out.plain_radius = surface.Cylinder().Radius();
        out.plain_axis = surface.Cylinder().Axis().Direction();
      }
    }
  }
  return out;
}

bool has_cylinder(const Faces& faces, double radius) {
  for (const double r : faces.cylinders) {
    if (std::abs(r - radius) <= 1.0e-6) {
      return true;
    }
  }
  return false;
}

double body_volume(mitcad::Document& document, const std::string& body) {
  const auto shape = document.body_shape(body);
  CHECK(shape != nullptr);
  return shape ? mitcad::geometry::volume(*shape) : std::nan("");
}

bool valid(mitcad::Document& document, const std::string& body) {
  const auto shape = document.body_shape(body);
  return shape && BRepCheck_Analyzer(shape->occt()).IsValid();
}

bool near(double a, double b, double relative) { return std::abs(a - b) <= relative * std::max(1.0, std::abs(b)); }

// The top-level objects of the JSON array whose '[' is at `open` in `text`,
// each as its text (strings with brackets in them skipped over).
std::vector<std::string> array_objects(const std::string& text, std::size_t open) {
  std::vector<std::string> out;
  if (open >= text.size() || text[open] != '[') {
    return out;
  }
  int depth = 0;
  bool in_string = false;
  bool escaped = false;
  std::size_t start = 0;
  for (std::size_t i = open; i < text.size(); ++i) {
    const char c = text[i];
    if (in_string) {
      if (escaped) {
        escaped = false;
      } else if (c == '\\') {
        escaped = true;
      } else if (c == '"') {
        in_string = false;
      }
      continue;
    }
    if (c == '"') {
      in_string = true;
    } else if (c == '[' || c == '{') {
      if (depth == 1 && c == '{') {
        start = i;
      }
      ++depth;
    } else if (c == ']' || c == '}') {
      --depth;
      if (depth == 1 && c == '}') {
        out.push_back(text.substr(start, i - start + 1));
      }
      if (depth == 0) {
        break;
      }
    }
  }
  return out;
}

// The items the `drawing` query's view group `group` (`view-section`)
// draws; empty without it.
std::vector<std::string> view_items(const std::string& drawn, const std::string& group) {
  std::vector<std::string> items;
  const std::size_t groups = drawn.find("\"groups\":[");
  if (groups == std::string::npos) {
    return items;
  }
  for (const std::string& g : array_objects(drawn, groups + 9)) {
    if (!contains(g, "\"id\":\"" + group + "\"") || !contains(g, R"("class":"view")")) {
      continue;
    }
    const std::size_t at = g.find("\"items\":[");
    if (at != std::string::npos) {
      const std::vector<std::string> own = array_objects(g, at + 8);
      items.insert(items.end(), own.begin(), own.end());
    }
  }
  return items;
}

// The first of the groups that the sheet draws (a projected view's group
// is named by the side it is seen from: `view-right` in third angle,
// `view-left` in first angle); empty when none is.
std::string drawn_group(const std::string& drawn, const std::vector<std::string>& candidates) {
  for (const std::string& group : candidates) {
    if (!view_items(drawn, group).empty()) {
      return group;
    }
  }
  return {};
}

constexpr const char* kNumber = "(-?[0-9.]+(?:[eE][-+]?[0-9]+)?)";

// A thin straight line of a view (a thread's root seen from the side), on
// the sheet.
struct Segment {
  double ax, ay, bx, by;
};

std::vector<Segment> thin_lines(const std::vector<std::string>& items) {
  std::vector<Segment> out;
  const std::string n = kNumber;
  const std::regex line("\"line\":\\[\\[" + n + "," + n + "\\],\\[" + n + "," + n + "\\]\\]");
  for (const std::string& item : items) {
    std::smatch m;
    if (contains(item, R"("pen":"thin")") && std::regex_search(item, m, line)) {
      out.push_back({std::stod(m[1].str()), std::stod(m[2].str()), std::stod(m[3].str()), std::stod(m[4].str())});
    }
  }
  return out;
}

// A thin arc of a view (a thread's root seen end on: three quarters of a
// circle), on the sheet; its angles in radians, counter-clockwise from
// `start` to `end`.
struct Bow {
  double cx, cy, radius, start, end;
};

double number_in(const std::string& text, const std::string& key) {
  std::smatch m;
  if (std::regex_search(text, m, std::regex("\"" + key + "\":" + kNumber))) {
    return std::stod(m[1].str());
  }
  return std::nan("");
}

std::vector<Bow> thin_arcs(const std::vector<std::string>& items) {
  std::vector<Bow> out;
  const std::string n = kNumber;
  const std::regex center("\"center\":\\[" + n + "," + n + "\\]");
  for (const std::string& item : items) {
    std::smatch m;
    if (contains(item, R"("pen":"thin")") && contains(item, "\"arc\":{") && std::regex_search(item, m, center)) {
      out.push_back({std::stod(m[1].str()), std::stod(m[2].str()), number_in(item, "radius"),
                     number_in(item, "start"), number_in(item, "end")});
    }
  }
  return out;
}

// Whether two lines lie on one another over more than a hair (sheet mm):
// the same root drawn twice.
bool overlapping(const Segment& p, const Segment& q) {
  const double dx = p.bx - p.ax;
  const double dy = p.by - p.ay;
  const double length = std::hypot(dx, dy);
  if (length < 1.0e-9) {
    return false;
  }
  const double ux = dx / length;
  const double uy = dy / length;
  const auto off = [&](double x, double y) { return std::abs((x - p.ax) * uy - (y - p.ay) * ux); };
  if (off(q.ax, q.ay) > 0.01 || off(q.bx, q.by) > 0.01) {
    return false;
  }
  const double s0 = (q.ax - p.ax) * ux + (q.ay - p.ay) * uy;
  const double s1 = (q.bx - p.ax) * ux + (q.by - p.ay) * uy;
  return std::min(length, std::max(s0, s1)) - std::max(0.0, std::min(s0, s1)) > 0.01;
}

// Whether the angle `a` lies on the arc (counter-clockwise from its start).
bool on_arc(const Bow& arc, double a) {
  const double two_pi = 2.0 * kPi;
  const double sweep = std::fmod(std::fmod(arc.end - arc.start, two_pi) + two_pi, two_pi);
  const double at = std::fmod(std::fmod(a - arc.start, two_pi) + two_pi, two_pi);
  return sweep < 1.0e-9 || at <= sweep;
}

// Whether two arcs of one circle overlap: the same root circle drawn
// twice.
bool overlapping(const Bow& p, const Bow& q) {
  if (std::hypot(p.cx - q.cx, p.cy - q.cy) > 0.01 || std::abs(p.radius - q.radius) > 0.01) {
    return false;
  }
  const double two_pi = 2.0 * kPi;
  const double q_sweep = std::fmod(std::fmod(q.end - q.start, two_pi) + two_pi, two_pi);
  const double p_sweep = std::fmod(std::fmod(p.end - p.start, two_pi) + two_pi, two_pi);
  return on_arc(p, q.start + 0.5 * q_sweep) || on_arc(q, p.start + 0.5 * p_sweep);
}

template <typename T> int overlaps_of(const std::vector<T>& items) {
  int count = 0;
  for (std::size_t i = 0; i < items.size(); ++i) {
    for (std::size_t j = i + 1; j < items.size(); ++j) {
      count += overlapping(items[i], items[j]) ? 1 : 0;
    }
  }
  return count;
}

// The number after `"key":` in a command's answer as an integer; -1
// without one.
int id_of(const std::string& text, const std::string& key) {
  std::smatch m;
  if (std::regex_search(text, m, std::regex("\"" + key + "\":([0-9]+)"))) {
    return std::stoi(m[1].str());
  }
  return -1;
}

// A drawing's id (`D2`) in add_drawing's answer.
std::string drawing_of(const std::string& text) {
  std::smatch m;
  if (std::regex_search(text, m, std::regex("\"drawing\":\"(D[0-9]+)\""))) {
    return m[1].str();
  }
  std::fprintf(stderr, "no drawing in %.300s\n", text.c_str());
  ++failures;
  return "D2";
}

// A point written after `"key":` (`"start":[x,y,z]`); NaNs without one.
struct Point3 {
  double x = std::nan("");
  double y = std::nan("");
  double z = std::nan("");
};

Point3 point_of(const std::string& text, const std::string& key) {
  const std::string n = kNumber;
  std::smatch m;
  Point3 p;
  if (std::regex_search(text, m, std::regex("\"" + key + "\":\\[" + n + "," + n + "," + n + "\\]"))) {
    p.x = std::stod(m[1].str());
    p.y = std::stod(m[2].str());
    p.z = std::stod(m[3].str());
  }
  return p;
}

// The hub's features from `first` on (F<first> the hub, then the bore, the
// radial hole and the thread), in the active component.
void build_hub(mitcad::Document& document, int first, double* plain_volume) {
  const std::string body = "F" + std::to_string(first) + ".b0";
  ran("the hub", document, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 30, "height": 20, "symmetric": true, "operation": "new_body"}})");
  ran("the bore", document, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 12, "height": 24, "symmetric": true, "operation": "cut"}})");
  ran("the radial hole", document, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "yz",
      "center": [0, 0], "diameter": 4.917468, "height": 20, "operation": "cut"}})");
  if (plain_volume != nullptr) {
    *plain_volume = body_volume(document, body);
  }
  const std::string hole = "F" + std::to_string(first + 2) + ":side0";
  const std::string thread = ran("the modelled thread", document,
                                 R"({"cmd": "add_feature", "def": {"type": "thread", "faces": [{"body": ")" + body +
                                     R"(", "face": ")" + hole +
                                     R"("}], "thread": {"designation": "M6x1"}, "modeled": true}})");
  CHECK(contains(thread, R"("error":null)"));
}

// The document exported to STEP and imported into a new design.
rust::Box<mitcad::Document> through_step(mitcad::Document& source, const fs::path& file) {
  ran("the export", source, R"({"cmd": "export", "path": )" + json_path(file) + "}");
  rust::Box<mitcad::Document> document = mitcad::new_document();
  ran("the import", *document, R"({"cmd": "import_file", "path": )" + json_path(file) + "}");
  return document;
}

std::string recognized(mitcad::Document& document, const std::string& body) {
  const std::string found = query(document, R"({"query": "recognize_threads", "body": ")" + body + R"("})");
  std::printf("recognize_threads: %.1200s\n", found.c_str());
  return found;
}

// The checks of one recognised M6x1 hole thread.
void m6_hole(const std::string& found) {
  CHECK(count_of(found, R"("index":)") == 1);
  CHECK(contains(found, R"("status":"matched")"));
  CHECK(contains(found, R"("convertible":true)"));
  CHECK(contains(found, R"("designation":"M6x1")"));
  CHECK(contains(found, R"("standard":"iso_metric")"));
  CHECK(contains(found, R"("internal":true)"));
  CHECK(contains(found, R"("right_handed":true)"));
  CHECK(contains(found, R"("starts":1)"));
  CHECK(near(number_of(found, "pitch"), 1.0, 1.0e-3));
  // From the bore (x about 5.2 to 6) out through the hub's side (x about
  // 14.7 to 15).
  const double length = number_of(found, "length");
  std::printf("the hub's thread: %.4f mm long\n", length);
  CHECK(length > 8.5 && length < 10.5);
  CHECK(contains(found, R"("problems":[])"));
}

// The body's faces outside the recognised thread, for the log: what the
// conversion must keep (or may merge into the plain face, on its cylinder).
void print_beside(mitcad::Document& document, const std::string& body, const std::string& found) {
  const auto shape = document.body_shape(body);
  if (!shape) {
    return;
  }
  for (int f = 0; f < shape->face_count(); ++f) {
    const auto& names = shape->face_names(f);
    const std::string name = names.empty() ? std::string("(unnamed)") : names.front();
    if (contains(found, "\"" + name + "\"")) {
      continue;
    }
    const BRepAdaptor_Surface surface(TopoDS::Face(shape->face(f)));
    const std::string radius =
        surface.GetType() == GeomAbs_Cylinder ? ", radius " + std::to_string(surface.Cylinder().Radius()) : "";
    std::printf("  beside the thread: %s, surface type %d%s\n", name.c_str(), static_cast<int>(surface.GetType()),
                radius.c_str());
  }
}

void hub(const fs::path& dir) {
  rust::Box<mitcad::Document> source = mitcad::new_document();
  double plain = 0.0;
  build_hub(*source, 1, &plain);
  std::printf("the hub with its plain hole: %.6f mm3\n", plain);
  rust::Box<mitcad::Document> document = through_step(*source, dir / "hub.step");
  const std::string body = first_body(*document);
  const double imported = body_volume(*document, body);
  const std::string found = recognized(*document, body);
  m6_hole(found);
  print_beside(*document, body, found);

  // Its drawing as imported: a front and a right view.
  ran("the drawing", *document, R"({"cmd": "add_drawing", "size": "A3"})");
  ran("the front view", *document, R"({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
      "direction": "front", "at": [120, 180], "scale": "2:1"})");
  ran("the right view", *document, R"({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
      "direction": "right", "at": [300, 180], "scale": "2:1"})");
  const std::string drawn_before = query(*document, R"({"query": "drawing", "drawing": "D1"})");

  // A second drawing (mitcad#5978): a front view, the view projected to
  // its right (the hole end on) and a section through the hole's axis
  // (the plane z = 0, seen from above: the hole lengthwise). A third one: a
  // right view with Thread Symbols off.
  const std::string views =
      drawing_of(ran("the views' drawing", *document, R"({"cmd": "add_drawing", "size": "A3"})"));
  const std::string front_view = std::to_string(
      id_of(ran("its front view", *document,
                R"({"cmd": "add_drawing_view", "drawing": ")" + views +
                    R"(", "type": "base", "direction": "front", "at": [120, 90], "scale": "2:1"})"),
            "view"));
  ran("the projected view", *document,
      R"({"cmd": "add_drawing_view", "drawing": ")" + views + R"(", "type": "projected", "parent": )" + front_view +
          R"(, "side": "right", "at": [240, 90]})");
  ran("the section view", *document,
      R"({"cmd": "add_drawing_view", "drawing": ")" + views + R"(", "type": "section", "parent": )" + front_view +
          R"(, "line": [[70, 90], [170, 90]], "at": [120, 200]})");
  const std::string unsymbolled =
      drawing_of(ran("the drawing without symbols", *document, R"({"cmd": "add_drawing", "size": "A3"})"));
  ran("its right view without symbols", *document,
      R"({"cmd": "add_drawing_view", "drawing": ")" + unsymbolled +
          R"(", "type": "base", "direction": "right", "at": [200, 150], "scale": "2:1", "thread_symbols": false})");
  const std::string unsymbolled_query = R"({"query": "drawing", "drawing": ")" + unsymbolled + R"("})";
  CHECK(count_of(query(*document, unsymbolled_query), R"("thread_symbols":false)") == 1);

  // A size that does not fit, and a thread that is not there: refused,
  // nothing changed.
  const std::string wrong = run(*document, R"({"cmd": "convert_threads", "body": ")" + body +
                                               R"(", "threads": [{"index": 0, "designation": "M8x1.25"}]})");
  CHECK(contains(wrong, "error: ") && contains(wrong, "does not fit"));
  const std::string missing =
      run(*document, R"({"cmd": "convert_threads", "body": ")" + body + R"(", "threads": [{"index": 3}]})");
  CHECK(contains(missing, "error: "));
  CHECK(near(body_volume(*document, body), imported, 1.0e-9));

  const std::string converted =
      ran("the conversion", *document,
          R"({"cmd": "convert_threads", "body": ")" + body + R"(", "threads": [{"index": 0}]})");
  std::printf("convert_threads: %s\n", converted.c_str());
  CHECK(contains(converted, R"("designation":"M6x1")"));
  std::smatch made;
  std::string conversion = "F2";
  if (std::regex_search(converted, made, std::regex("\"conversion\":\"(F[0-9]+)\""))) {
    conversion = made[1].str();
  }
  const auto converted_ok = [&](const char* when) {
    std::printf("%s\n", when);
    CHECK(valid(*document, body));
    const auto shape = document->body_shape(body);
    if (!shape) {
      return;
    }
    const Faces faces = faces_of(*shape, conversion);
    std::printf("  %d plain faces of radius %.6f, %d spline faces\n", faces.plain, faces.plain_radius,
                faces.splines);
    CHECK(faces.plain >= 1);
    CHECK(std::abs(faces.plain_radius - kM6Minor / 2.0) <= 1.0e-6);
    CHECK(std::abs(std::abs(faces.plain_axis.X()) - 1.0) <= 1.0e-9);
    CHECK(faces.splines == 0);
    // The bore and the hub's side stay.
    CHECK(has_cylinder(faces, 6.0));
    CHECK(has_cylinder(faces, 15.0));
    const double volume = body_volume(*document, body);
    std::printf("  volume %.6f mm3 (the plain hub %.6f)\n", volume, plain);
    CHECK(near(volume, plain, 1.0e-5));
    const std::string threads = query(*document, R"({"query": "threads", "cosmetic": true})");
    CHECK(contains(threads, R"("designation":"M6x1")"));
    CHECK(contains(threads, R"("internal":true)"));
    CHECK(contains(threads, R"("modeled":false)"));
    // The plain body has no thread left to recognise.
    CHECK(contains(query(*document, R"({"query": "recognize_threads", "body": ")" + body + R"("})"),
                   R"("threads":[])"));
  };
  converted_ok("converted");

  // The views draw the thread by the convention: no helices, the roots'
  // thin lines.
  const std::string drawn_after = query(*document, R"({"query": "drawing", "drawing": "D1"})");
  const int items_before = count_of(drawn_before, R"("pen":)");
  const int items_after = count_of(drawn_after, R"("pen":)");
  const int thin_before = count_of(drawn_before, R"("pen":"thin")");
  const int thin_after = count_of(drawn_after, R"("pen":"thin")");
  std::printf("drawn items %d -> %d, thin %d -> %d\n", items_before, items_after, thin_before, thin_after);
  CHECK(items_after < items_before);
  CHECK(thin_after > thin_before);
  CHECK(!contains(drawn_after, "not drawn"));
  const std::string exported = ran("the drawing's export", *document,
                                   R"({"cmd": "export_drawing", "drawing": "D1", "path": )" +
                                       json_path(dir / "hub.svg") + "}");
  CHECK(!contains(exported, "not drawn"));
  CHECK(fs::exists(dir / "hub.svg"));

  // The projected and the section view draw the thread by the convention
  // once (mitcad#5978): the section its two roots as thin lines along the
  // hole, none of them twice; the projected view its root circle, 6 across
  // at 2:1, as one thin arc.
  const std::string drawn_views = query(*document, R"({"query": "drawing", "drawing": ")" + views + R"("})");
  CHECK(count_of(drawn_views, R"("thread_symbols":true)") == 3);
  CHECK(!contains(drawn_views, "not drawn"));
  const std::vector<Segment> roots = thin_lines(view_items(drawn_views, "view-section"));
  std::printf("the section view: %d thin lines, %d drawn twice\n", static_cast<int>(roots.size()),
              overlaps_of(roots));
  CHECK(roots.size() >= 2);
  CHECK(overlaps_of(roots) == 0);
  const std::string end_on = drawn_group(drawn_views, {"view-right", "view-left", "view-V2"});
  const std::vector<Bow> circles = thin_arcs(view_items(drawn_views, end_on));
  int root_circles = 0;
  for (const Bow& arc : circles) {
    root_circles += std::abs(arc.radius - 6.0) <= 0.05 ? 1 : 0;
  }
  std::printf("the projected view (%s): %d thin arcs, %d of the root, %d drawn twice\n", end_on.c_str(),
              static_cast<int>(circles.size()), root_circles, overlaps_of(circles));
  CHECK(root_circles == 1);
  CHECK(overlaps_of(circles) == 0);
  // The view with Thread Symbols off keeps it off, and draws no root.
  const std::string drawn_unsymbolled = query(*document, unsymbolled_query);
  CHECK(count_of(drawn_unsymbolled, R"("thread_symbols":false)") == 1);
  const std::vector<Bow> plain_circles = thin_arcs(view_items(drawn_unsymbolled, "view-right"));
  std::printf("the view without symbols: %d thin arcs\n", static_cast<int>(plain_circles.size()));
  CHECK(view_items(drawn_unsymbolled, "view-right").size() > 0);
  CHECK(plain_circles.empty());

  // Undo brings the grooves back, redo takes them again.
  ran("undo", *document, R"({"cmd": "undo"})");
  CHECK(near(body_volume(*document, body), imported, 1.0e-9));
  CHECK(count_of(query(*document, R"({"query": "recognize_threads", "body": ")" + body + R"("})"),
                 R"("index":)") == 1);
  ran("redo", *document, R"({"cmd": "redo"})");
  converted_ok("redone");

  ran("the recompute", *document, R"({"cmd": "recompute", "all": true})");
  converted_ok("recomputed");

  const std::string saved(document->to_json());
  CHECK(contains(saved, R"("thread_conversion")"));
  try {
    rust::Box<mitcad::Document> opened = mitcad::load_document(saved);
    ran("the recompute opened again", *opened, R"({"cmd": "recompute", "all": true})");
    document = std::move(opened);
    converted_ok("opened again");
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "the saved design does not open: %s\n", error.what());
    ++failures;
  }
}

// The label Undo and Redo show, as the document query gives them.
std::string history_of(mitcad::Document& document) {
  const std::string state = query(document, R"({"query": "document"})");
  std::string labels;
  for (const char* key : {"undo", "redo"}) {
    std::smatch m;
    CHECK(std::regex_search(state, m, std::regex(std::string("\"") + key + "\":(null|\"[^\"]*\")")));
    labels += std::string(key) + " " + m[1].str() + "; ";
  }
  return labels;
}

// Convert Threads cancelled after its first evaluation, the conversion:
// nothing of it stays, and a step undone before it can still be redone.
void cancelled_conversion(mitcad::Document& document, const std::string& body) {
  ran("a parameter", document, R"({"cmd": "add_parameter", "name": "Kept", "expression": "5 mm"})");
  ran("the parameter undone", document, R"({"cmd": "undo"})");
  const std::string before = std::string(document.to_json());
  const std::string history = history_of(document);
  std::printf("before the cancelled conversion: %s\n", history.c_str());
  CHECK(!contains(history, "redo null"));
  const double volume = body_volume(document, body);
  const rust::Box<mitcad::JobControl> control = mitcad::new_job_control();
  control->set_test_cancel_after(1);
  document.attach_job(*control);
  const std::string error =
      run(document, R"({"cmd": "convert_threads", "body": ")" + body + R"(", "threads": [{"index": 0}]})");
  document.detach_job();
  std::printf("the cancelled conversion: %s\n", error.c_str());
  CHECK(contains(error, "the computation was canceled"));
  CHECK(control->is_cancelled() && control->progress().evaluated == 1);
  CHECK(std::string(document.to_json()) == before);
  CHECK(history_of(document) == history);
  CHECK(near(body_volume(document, body), volume, 1.0e-9));
}

void shaft(const fs::path& dir) {
  rust::Box<mitcad::Document> source = mitcad::new_document();
  ran("the rod", *source, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 10, "height": 30, "operation": "new_body"}})");
  ran("the modelled thread", *source, R"({"cmd": "add_feature", "def": {"type": "thread",
      "faces": [{"body": "F1.b0", "face": "F1:side0"}], "thread": {"designation": "M10x1.5"},
      "modeled": true}})");
  rust::Box<mitcad::Document> document = through_step(*source, dir / "shaft.step");
  const std::string body = first_body(*document);
  const std::string found = recognized(*document, body);
  CHECK(count_of(found, R"("index":)") == 1);
  CHECK(contains(found, R"("status":"matched")"));
  CHECK(contains(found, R"("designation":"M10x1.5")"));
  CHECK(contains(found, R"("internal":false)"));
  CHECK(near(number_of(found, "pitch"), 1.5, 1.0e-3));
  const double length = number_of(found, "length");
  std::printf("the shaft's thread: %.4f mm long\n", length);
  CHECK(length > 29.0 && length <= 30.0 + 1.0e-6);
  cancelled_conversion(*document, body);
  const std::string converted = ran("the conversion", *document,
                                    R"({"cmd": "convert_threads", "body": ")" + body +
                                        R"(", "threads": [{"index": 0}]})");
  CHECK(contains(converted, R"("designation":"M10x1.5")"));
  CHECK(contains(converted, R"("internal":false)"));
  CHECK(valid(*document, body));
  const double volume = body_volume(*document, body);
  std::printf("the converted rod: %.6f mm3\n", volume);
  CHECK(near(volume, kPi * 25.0 * 30.0, 1.0e-5));
  const auto shape = document->body_shape(body);
  if (shape) {
    std::smatch made;
    std::string conversion = "F2";
    if (std::regex_search(converted, made, std::regex("\"conversion\":\"(F[0-9]+)\""))) {
      conversion = made[1].str();
    }
    const Faces faces = faces_of(*shape, conversion);
    CHECK(faces.plain >= 1);
    CHECK(std::abs(faces.plain_radius - 5.0) <= 1.0e-6);
    CHECK(faces.splines == 0);
  }
  CHECK(contains(query(*document, R"({"query": "threads", "cosmetic": true})"), R"("designation":"M10x1.5")"));
}

void repeated(const fs::path& dir) {
  rust::Box<mitcad::Document> source = mitcad::new_document();
  ran("the component", *source, R"({"cmd": "create_component", "name": "Hub"})");
  build_hub(*source, 1, nullptr);
  ran("the root", *source, R"({"cmd": "activate_component", "component": "C0"})");
  ran("the copy", *source, R"({"cmd": "copy_occurrence", "occurrence": "Hub:1",
      "transform": {"translation": [60, 0, 0]}})");
  rust::Box<mitcad::Document> document = through_step(*source, dir / "hubs.step");
  CHECK(contains(query(*document, R"({"query": "components"})"), R"("occurrences":2)"));
  const std::string body = first_body(*document);
  CHECK(count_of(query(*document, R"({"query": "bodies"})"), R"("uid":")") == 1);
  const std::string found = recognized(*document, body);
  m6_hole(found);
  print_beside(*document, body, found);
  const std::string converted = ran("the conversion", *document,
                                    R"({"cmd": "convert_threads", "body": ")" + body +
                                        R"(", "threads": [{"index": 0}]})");
  CHECK(count_of(converted, R"("conversion":)") == 1);
  CHECK(valid(*document, body));
  // Both placements show the one converted body.
  CHECK(count_of(query(*document, R"({"query": "instances"})"), R"("body":")") == 2);
  CHECK(count_of(query(*document, R"({"query": "threads", "cosmetic": true})"), R"("designation":"M6x1")") >= 1);
}

void plain(const fs::path& dir) {
  rust::Box<mitcad::Document> source = mitcad::new_document();
  ran("the rod", *source, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 20, "height": 40, "symmetric": true, "operation": "new_body"}})");
  ran("the bore", *source, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 8, "height": 50, "symmetric": true, "operation": "cut"}})");
  ran("the outer groove", *source, R"({"cmd": "add_feature", "def": {"type": "torus", "plane": "xy",
      "center": [0, 0], "diameter": 20, "section_diameter": 2, "operation": "cut"}})");
  ran("the bore's groove", *source, R"({"cmd": "add_feature", "def": {"type": "torus", "plane": "xy",
      "center": [0, 0], "diameter": 8, "section_diameter": 2, "operation": "cut"}})");
  rust::Box<mitcad::Document> document = through_step(*source, dir / "plain.step");
  const std::string body = first_body(*document);
  const std::string found = recognized(*document, body);
  CHECK(contains(found, R"("threads":[])"));
}

// The lowest and highest z of two points.
std::pair<double, double> z_range(const Point3& a, const Point3& b) {
  return {std::min(a.z, b.z), std::max(a.z, b.z)};
}

// A block 20 across and 20 high about Z (z -10 to 10) with a bore of
// M6x1's minor diameter through it, threaded M6x1 (modelled) over
// `threaded` from one end of the bore: the bore runs on, plain, past the
// thread (mitcad#5978). Recognised, the thread is `threaded` long, and the
// plain stretch is no part of it, however short; converted, the body is
// the plain block again and the cosmetic thread covers the thread's span,
// not the stretch the plain face runs on into.
void stretch(const fs::path& dir, double threaded, const char* file) {
  rust::Box<mitcad::Document> source = mitcad::new_document();
  ran("the block", *source, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 20, "height": 20, "symmetric": true, "operation": "new_body"}})");
  ran("the bore", *source, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 4.917468, "height": 24, "symmetric": true, "operation": "cut"}})");
  const double plain_volume = body_volume(*source, "F1.b0");
  ran("the modelled thread", *source,
      R"({"cmd": "add_feature", "def": {"type": "thread", "faces": [{"body": "F1.b0", "face": "F2:side0"}],
          "thread": {"designation": "M6x1"}, "modeled": true, "length": )" +
          std::to_string(threaded) + "}}");
  rust::Box<mitcad::Document> document = through_step(*source, dir / file);
  const std::string body = first_body(*document);
  const std::string found = recognized(*document, body);
  CHECK(count_of(found, R"("index":)") == 1);
  CHECK(contains(found, R"("designation":"M6x1")"));
  CHECK(contains(found, R"("internal":true)"));
  CHECK(contains(found, R"("problems":[])"));
  const double length = number_of(found, "length");
  const auto [low, high] = z_range(point_of(found, "start"), point_of(found, "end"));
  std::printf("the thread: %.4f mm long (threaded %.4f), z %.4f to %.4f\n", length, threaded, low, high);
  CHECK(std::abs(length - threaded) <= 0.15);
  // From one end of the bore, not over the plain stretch at the other.
  CHECK((std::abs(high - 10.0) <= 0.15 && std::abs(low - (10.0 - threaded)) <= 0.15) ||
        (std::abs(low + 10.0) <= 0.15 && std::abs(high - (threaded - 10.0)) <= 0.15));
  print_beside(*document, body, found);

  const std::string converted = ran("the conversion", *document,
                                    R"({"cmd": "convert_threads", "body": ")" + body +
                                        R"(", "threads": [{"index": 0}]})");
  std::printf("convert_threads: %s\n", converted.c_str());
  CHECK(contains(converted, R"("designation":"M6x1")"));
  std::string conversion = "F2";
  std::smatch made;
  if (std::regex_search(converted, made, std::regex("\"conversion\":\"(F[0-9]+)\""))) {
    conversion = made[1].str();
  }
  CHECK(valid(*document, body));
  const double volume = body_volume(*document, body);
  std::printf("the converted block: %.6f mm3 (the plain block %.6f)\n", volume, plain_volume);
  CHECK(near(volume, plain_volume, 1.0e-5));
  if (const auto shape = document->body_shape(body)) {
    const Faces faces = faces_of(*shape, conversion);
    std::printf("  %d plain faces of radius %.6f, %d spline faces\n", faces.plain, faces.plain_radius,
                faces.splines);
    CHECK(faces.plain >= 1);
    CHECK(std::abs(faces.plain_radius - kM6Minor / 2.0) <= 1.0e-6);
    CHECK(faces.splines == 0);
  }
  // The cosmetic thread over the thread's span, not the whole bore.
  const std::string threads = query(*document, R"({"query": "threads", "cosmetic": true})");
  std::printf("threads: %.800s\n", threads.c_str());
  CHECK(contains(threads, R"("designation":"M6x1")"));
  const auto [from, to] = z_range(point_of(threads, "start"), point_of(threads, "end"));
  std::printf("the cosmetic thread: z %.4f to %.4f\n", from, to);
  CHECK(std::abs(from - low) <= 0.15 && std::abs(to - high) <= 0.15);
  CHECK(to - from < 20.0 - 0.3);
  CHECK(contains(query(*document, R"({"query": "recognize_threads", "body": ")" + body + R"("})"),
                 R"("threads":[])"));
  // One undo step takes the conversion and the cosmetic thread back.
  ran("undo", *document, R"({"cmd": "undo"})");
  CHECK(!contains(query(*document, R"({"query": "threads", "cosmetic": true})"), R"("designation":"M6x1")"));
  CHECK(count_of(query(*document, R"({"query": "recognize_threads", "body": ")" + body + R"("})"),
                 R"("index":)") == 1);
}

// What a thread and its conversion must come to: the thread's span and how
// far its ends may lie from it, the plain face's radius and the body's
// volume with that face.
struct Expected {
  const char* designation;
  bool internal;
  double length;
  double slack;
  double radius;
  double volume;
};

// Recognises the first body's one thread as convertible, converts it and
// checks the result: valid, plain, of the expected volume, the cosmetic
// thread over the thread's span. Returns the body's faces.
Faces converts(mitcad::Document& document, const Expected& expected) {
  const std::string body = first_body(document);
  const std::string found = recognized(document, body);
  CHECK(count_of(found, R"("index":)") == 1);
  CHECK(contains(found, R"("status":"matched")"));
  // Not inside CHECK: MSVC's preprocessor refuses a raw string beside an escaped quote there.
  const std::string designation = std::string(R"("designation":")") + expected.designation + "\"";
  CHECK(contains(found, designation));
  CHECK(contains(found, expected.internal ? R"("internal":true)" : R"("internal":false)"));
  CHECK(contains(found, R"("convertible":true)"));
  CHECK(contains(found, R"("problems":[])"));
  const double length = number_of(found, "length");
  const auto [low, high] = z_range(point_of(found, "start"), point_of(found, "end"));
  std::printf("the thread: %.4f mm long (expected %.4f), z %.4f to %.4f\n", length, expected.length, low, high);
  CHECK(std::abs(length - expected.length) <= expected.slack);
  print_beside(document, body, found);

  const std::string converted =
      ran("the conversion", document,
          R"({"cmd": "convert_threads", "body": ")" + body + R"(", "threads": [{"index": 0}]})");
  std::printf("convert_threads: %s\n", converted.c_str());
  std::string conversion;
  std::smatch made;
  if (std::regex_search(converted, made, std::regex("\"conversion\":\"(F[0-9]+)\""))) {
    conversion = made[1].str();
  }
  CHECK(!conversion.empty());
  CHECK(valid(document, body));
  const double volume = body_volume(document, body);
  std::printf("the converted body: %.6f mm3 (expected %.6f)\n", volume, expected.volume);
  CHECK(near(volume, expected.volume, 1.0e-5));
  Faces faces;
  if (const auto shape = document.body_shape(body)) {
    faces = faces_of(*shape, conversion);
    std::printf("  %d plain faces of radius %.6f, %d spline faces\n", faces.plain, faces.plain_radius,
                faces.splines);
    CHECK(faces.plain >= 1);
    CHECK(std::abs(faces.plain_radius - expected.radius) <= 1.0e-6);
    CHECK(faces.splines == 0);
  }
  const std::string threads = query(document, R"({"query": "threads", "cosmetic": true})");
  CHECK(contains(threads, designation));
  const auto [from, to] = z_range(point_of(threads, "start"), point_of(threads, "end"));
  std::printf("the cosmetic thread: z %.4f to %.4f\n", from, to);
  CHECK(std::abs(from - low) <= expected.slack && std::abs(to - high) <= expected.slack);
  CHECK(contains(query(document, R"({"query": "recognize_threads", "body": ")" + body + R"("})"),
                 R"("threads":[])"));
  return faces;
}

// The rod of mitcad#6561, 10 across and 30 long, threaded M10x1.5 over 12
// of it; `fade` more of the thread's fields.
void threaded_rod(mitcad::Document& document, const std::string& fade) {
  ran("the rod", document, R"({"cmd": "add_feature", "name": "Rod", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 10, "height": 30, "operation": "new_body"}})");
  ran("the modelled thread", document, R"({"cmd": "add_feature", "name": "Thread", "def": {"type": "thread",
      "faces": [{"body": "F1.b0", "face": "F1:side0"}], "thread": {"designation": "M10x1.5", "class": "6g"},
      "modeled": true, "length": 12)" + fade + "}}");
}

// The rod as it was made, and through a STEP file: its grooves end inside
// the shank, and the plain face continues the shank's cylinder.
void partial(const fs::path& dir, bool step) {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  threaded_rod(*document, "");
  if (step) {
    document = through_step(*document, dir / "partial.step");
  }
  const Faces faces = converts(*document, {"M10x1.5", false, 12.0, 0.15, 5.0, kPi * 25.0 * 30.0});
  for (const double radius : faces.cylinders) {
    CHECK(std::abs(radius - 5.0) <= 1.0e-6);
  }
}

// The rod whose grooves fade out of it over 2.5 pitches past the 12 mm:
// their end is a cone, part of the thread.
void run_out() {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  threaded_rod(*document, R"(, "fade": {})");
  converts(*document, {"M10x1.5", false, 15.75, 0.3, 5.0, kPi * 25.0 * 30.0});
}

// The area of the body's flat faces square to Z at z 0.
double area_at_zero(const mitcad::geometry::Shape& body) {
  double area = 0.0;
  for (int f = 0; f < body.face_count(); ++f) {
    const TopoDS_Face face = TopoDS::Face(body.face(f));
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane || std::abs(surface.Plane().Axis().Direction().Z()) < 1.0 - 1.0e-9 ||
        std::abs(surface.Plane().Location().Z()) > 1.0e-6) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    area += props.Mass();
  }
  return area;
}

// A thread M10x1.5 of 12 (z -12 to 0) beside a shank of `diameter` and 18
// (z 0 to 18), joined after the thread was made, or the thread cut into the
// joined body (`joined_first`), through a STEP file. The plain face ends at
// the shoulder, which stays; with a shank of 10 there is none.
void shank(const fs::path& dir, double diameter, bool joined_first) {
  rust::Box<mitcad::Document> source = mitcad::new_document();
  ran("the threaded part", *source, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 10, "height": -12, "operation": "new_body"}})");
  const std::string join = R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": )" + std::to_string(diameter) + R"(, "height": 18, "operation": "join"}})";
  if (joined_first) {
    ran("the shank", *source, join);
  }
  ran("the modelled thread", *source, R"({"cmd": "add_feature", "def": {"type": "thread",
      "faces": [{"body": "F1.b0", "face": "F1:side0"}], "thread": {"designation": "M10x1.5", "class": "6g"},
      "modeled": true}})");
  if (!joined_first) {
    ran("the shank", *source, join);
  }
  rust::Box<mitcad::Document> document = through_step(*source, dir / "shank.step");
  const double radius = 0.5 * diameter;
  const Faces faces =
      converts(*document, {"M10x1.5", false, 12.0, 0.15, 5.0, kPi * (25.0 * 12.0 + radius * radius * 18.0)});
  CHECK(has_cylinder(faces, 5.0));
  CHECK(has_cylinder(faces, radius));
  if (const auto shape = document->body_shape(first_body(*document))) {
    const double shoulder = kPi * std::abs(radius * radius - 25.0);
    const double area = area_at_zero(*shape);
    std::printf("the shoulder: %.6f mm2 (expected %.6f)\n", area, shoulder);
    CHECK(std::abs(area - shoulder) <= 1.0e-3);
  }
}

// A block 20 across and `height` high from z 0 with a bore of M6x1's minor
// diameter `depth` deep from z 0 and what `opening` cuts at its start,
// tapped M6x1 over the whole bore (`length`), through a STEP file. The bore
// is plain again, and its floor, countersink or counterbore stay.
void tapped(const fs::path& dir, double height, double depth, const std::string& opening, double length,
            double slack) {
  rust::Box<mitcad::Document> source = mitcad::new_document();
  ran("the block", *source, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 20, "height": )" + std::to_string(height) + R"(, "operation": "new_body"}})");
  ran("the bore", *source, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 4.917468, "height": )" + std::to_string(depth) + R"(, "operation": "cut"}})");
  if (!opening.empty()) {
    ran("the bore's opening", *source, opening);
  }
  const double plain_volume = body_volume(*source, "F1.b0");
  ran("the modelled thread", *source, R"({"cmd": "add_feature", "def": {"type": "thread",
      "faces": [{"body": "F1.b0", "face": "F2:side0"}], "thread": {"designation": "M6x1"}, "modeled": true}})");
  rust::Box<mitcad::Document> document = through_step(*source, dir / "tapped.step");
  converts(*document, {"M6x1", true, length, slack, kM6Minor / 2.0, plain_volume});
}

// A rod of four turns with a small block set into its grooves, lower than
// the crests and wider than the metal between two grooves at its top: the
// plain face would cover the block's top, so the thread cannot be converted.
// The query says so before the command does, with the same reason, and the
// body stays as it was.
void refused() {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  ran("the rod", *document, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
      "center": [0, 0], "diameter": 10, "height": 6, "symmetric": true, "operation": "new_body"}})");
  ran("the modelled thread", *document, R"({"cmd": "add_feature", "def": {"type": "thread",
      "faces": [{"body": "F1.b0", "face": "F1:side0"}], "thread": {"designation": "M10x1.5"},
      "modeled": true}})");
  ran("the block in the grooves", *document, R"({"cmd": "add_feature", "def": {"type": "box", "plane": "yz",
      "corner": [-0.5, -0.5], "length": 1, "width": 1, "height": 4.6, "operation": "join"}})");
  const std::string body = first_body(*document);
  const double before = body_volume(*document, body);
  const std::string found = recognized(*document, body);
  CHECK(count_of(found, R"("index":)") == 1);
  CHECK(contains(found, R"("designation":"M10x1.5")"));
  CHECK(contains(found, R"("convertible":false)"));
  std::string problem;
  std::smatch said;
  if (std::regex_search(found, said, std::regex("\"problems\":\\[\"([^\"]*)\""))) {
    problem = said[1].str();
  }
  std::printf("the problem: %s\n", problem.c_str());
  CHECK(contains(problem, "cannot be replaced by a plain face"));
  // The geometry's refusal, not a new face the query did not find.
  CHECK(!contains(problem, "no plain face took the grooves' place"));
  const std::string answer =
      run(*document, R"({"cmd": "convert_threads", "body": ")" + body + R"(", "threads": [{"index": 0}]})");
  std::printf("convert_threads: %s\n", answer.c_str());
  CHECK(contains(answer, "error: "));
  CHECK(!problem.empty() && contains(answer, problem));
  CHECK(near(body_volume(*document, body), before, 1.0e-9));
  CHECK(!contains(query(*document, R"({"query": "threads", "cosmetic": true})"), R"("designation":"M10x1.5")"));
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(thread_recognition) {
  const std::string part = argc > 1 ? argv[1] : "";
  const fs::path dir = argc > 2 ? fs::path(argv[2]) : fs::path("thread-recognition-files");
  std::error_code ignored;
  fs::create_directories(dir / part, ignored);
  if (part == "hub") {
    hub(dir / part);
  } else if (part == "shaft") {
    shaft(dir / part);
  } else if (part == "repeated") {
    repeated(dir / part);
  } else if (part == "plain") {
    plain(dir / part);
  } else if (part == "stretch") {
    stretch(dir / part, 12.0, "stretch.step");
  } else if (part == "short_stretch") {
    stretch(dir / part, 19.4, "short-stretch.step");
  } else if (part == "partial") {
    partial(dir / part, false);
  } else if (part == "partial_step") {
    partial(dir / part, true);
  } else if (part == "run_out") {
    run_out();
  } else if (part == "shank8") {
    shank(dir / part, 8.0, false);
  } else if (part == "shank10") {
    shank(dir / part, 10.0, false);
  } else if (part == "shank12") {
    shank(dir / part, 12.0, false);
  } else if (part == "stepped12") {
    shank(dir / part, 12.0, true);
  } else if (part == "tapped") {
    tapped(dir / part, 10.0, 12.0, "", 10.0, 0.15);
  } else if (part == "countersunk") {
    // The grooves start in the countersink, at the thread's major diameter.
    tapped(dir / part, 10.0, 12.0, R"({"cmd": "add_feature", "def": {"type": "cone", "plane": "xy",
        "center": [0, 0], "radius": 3.6, "top_radius": 2.4, "height": 1.2, "operation": "cut"}})", 9.4, 0.8);
  } else if (part == "blind") {
    tapped(dir / part, 14.0, 8.0, "", 8.0, 0.15);
  } else if (part == "counterbore") {
    tapped(dir / part, 12.0, 14.0, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
        "center": [0, 0], "diameter": 10, "height": 4, "operation": "cut"}})", 8.0, 0.15);
  } else if (part == "refused") {
    refused();
  } else {
    std::fprintf(stderr, "usage: thread_recognition hub|shaft|repeated|plain|stretch|short_stretch|partial|"
                         "partial_step|run_out|shank8|shank10|shank12|stepped12|tapped|countersunk|blind|"
                         "counterbore|refused <folder>\n");
    return 2;
  }
  if (failures == 0) {
    std::printf("thread_recognition %s: all checks passed\n", part.c_str());
  }
  return failures == 0 ? 0 : 1;
}
