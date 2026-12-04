// SPDX-License-Identifier: MIT
// The copper and silkscreen of an inserted circuit board (mitcad#3006,
// GitHub mitcad/Mitcad#1017) through the model and the real kernel.
//
// Parts (one ctest each):
//   arc_joint: the reader's synthetic test board of three tracks, written
//     for MitCad (MIT; core/pcb/testdata/arc_joint.kicad_pcb, the same
//     text): a straight track 4 mm long, the arc track of radius 0.8 mm
//     bending it by 60° and the straight track 2.5 mm long after it, all
//     0.2 mm wide, whose bands' corners at the two joints are computed
//     some 1e-7 mm apart. Inserted with the copper, the top copper body
//     covers 1.4990 mm² (the tracks' length 7.3378 mm times their width
//     and one round end's disk; a volume of 0.0525 mm³ at 0.035 mm): all
//     three tracks. Corners that near made the kernel's fuse of the sweeps
//     drop a whole track without a word.
//   drilled: a 10 x 10 mm board with a via, a track running into it and a
//     silkscreen line across it, inserted with all holes, the copper and
//     the silkscreen: the via's hole goes through the board, the copper of
//     both sides and the silkscreen line, which it splits in two; the
//     silkscreen stays one white body, and no message says copper is
//     missing.
//   reported_board <board>: the reporter's larger board (mitcad#3142,
//     never committed; core/tests/board-layers-reported-board-test.cmake
//     unpacks it from the private test files and passes its path), a demo
//     board without its zone fills: 278 pads (273 with copper: 116 on the
//     top, 157 on the bottom), 87 vias, 1113 straight and 180 arc tracks,
//     each arc's ends meeting straight tracks. Inserted with all holes, the
//     copper and the silkscreen: no layer is left out or missing outlines,
//     the top copper covers 190.557 mm² and the bottom 138.700 mm²
//     (the reader's outlines united, about 197.04 and 145.18 mm², less
//     the 87 via holes through both sides, 6.480 mm²; the board has no
//     text on copper), a point in the
//     middle of each pad with copper and four towards its corners lie in
//     the copper body of its side (one not drilled away), and every
//     silkscreen body is white. Its markings (mitcad#3192): the four logo
//     footprints, only artwork on the bottom's solder mask, make no
//     components; each side's mask artwork is one valid gold body, a point
//     on the first logo's ring in the bottom's; the board's title lies in
//     the bottom's silkscreen body where the file places it. The insert's
//     time is printed.
//   reported_stand_ins <board> <models folder>: the same board's
//     stand-ins and its part left out of the bill of materials
//     (mitcad#3193; see `reported_stand_ins` below).
//   reported <board file>: the board of GitHub mitcad/Mitcad#1016
//     (mitcad#3009; never committed: core/tests/board-layers-reported-test.cmake
//     unpacks it from the reported archive and passes its path), inserted
//     with all holes and the copper. Its two ground pours are zone fills
//     whose holes are joined to their outlines by cuts of no width (one
//     hole on the top, six on the bottom); read as one loop each, the top
//     copper could not be built and the whole board was refused. Now the
//     board comes in with its 89 components (its four logos, only
//     artwork on the solder mask, make none since mitcad#3192) and 88
//     holes, no layer is left out, both copper bodies are valid and hold at least their pour's
//     area less its holes and every drilled hole (253 mm² on the top, 364
//     mm² on the bottom), points that only the pour covers are in them and
//     points just inside the pours' holes (their clearances) are not.

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <memory>
#include <sstream>
#include <stdexcept>
#include <string>
#include <system_error>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <Bnd_Box.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_board_layers.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;
constexpr double kCopper = 0.035;
constexpr double kSilkscreen = 0.01;
constexpr double kMask = 0.005;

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

// The text of the string field `key` of a flat JSON object, empty when it
// has none.
std::string field(const std::string& object, const std::string& key) {
  const std::string start = "\"" + key + "\":\"";
  const std::size_t at = object.find(start);
  if (at == std::string::npos) {
    return {};
  }
  const std::size_t from = at + start.size();
  const std::size_t to = object.find('"', from);
  return to == std::string::npos ? std::string() : object.substr(from, to - from);
}

struct Body {
  std::string uid;
  std::string name;
  std::string appearance;
};

// The design's bodies (the `bodies` query's flat objects).
std::vector<Body> bodies(const mitcad::Document& document) {
  const std::string text(document.query(R"({"query": "bodies"})"));
  std::vector<Body> found;
  std::size_t at = text.find('[');
  while (at != std::string::npos && (at = text.find('{', at)) != std::string::npos) {
    const std::size_t end = text.find('}', at);
    if (end == std::string::npos) {
      break;
    }
    const std::string object = text.substr(at, end - at + 1);
    found.push_back({field(object, "uid"), field(object, "name"), field(object, "appearance")});
    at = end + 1;
  }
  return found;
}

// The bodies whose names begin with `name`.
std::vector<Body> named(const std::vector<Body>& all, const std::string& name) {
  std::vector<Body> out;
  for (const Body& body : all) {
    if (body.name.rfind(name, 0) == 0) {
      out.push_back(body);
    }
  }
  return out;
}

// The volume of the one body named `name` (NaN, failing, without one).
double volume_of(const mitcad::Document& document, const std::vector<Body>& all, const std::string& name) {
  const std::vector<Body> found = named(all, name);
  CHECK(found.size() == 1);
  if (found.size() != 1) {
    std::fprintf(stderr, "%zu bodies named %s\n", found.size(), name.c_str());
    return std::nan("");
  }
  const auto shape = document.body_shape(found.front().uid);
  CHECK(shape != nullptr);
  if (!shape) {
    return std::nan("");
  }
  CHECK(BRepCheck_Analyzer(shape->occt()).IsValid());
  const double volume = mitcad::geometry::volume(*shape);
  std::printf("%s (%s): %.9f mm3\n", name.c_str(), found.front().uid.c_str(), volume);
  return volume;
}

void near(const char* what, double value, double expected, double tolerance) {
  std::printf("%s: %.9f, expected %.9f\n", what, value, expected);
  CHECK(std::abs(value - expected) <= tolerance);
}

// A new folder holding `text` as board.kicad_pcb, and the file.
std::filesystem::path board_file(const char* part, const std::string& text) {
  const std::filesystem::path dir =
      std::filesystem::temp_directory_path() /
      ("mitcad-board-layers-" + std::string(part) + "-" +
       std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
  std::filesystem::create_directories(dir);
  const std::filesystem::path file = dir / "board.kicad_pcb";
  std::ofstream(file, std::ios::binary) << text;
  return file;
}

// The board inserted with `options` (JSON fields); its reply.
std::string insert(mitcad::Document& document, const std::filesystem::path& file, const std::string& options) {
  const std::string reply =
      run(document, R"({"cmd": "insert_board", "path": ")" + file.generic_string() + "\"" + options + "}");
  std::printf("insert_board: %s\n", reply.c_str());
  CHECK(contains(reply, R"("component")"));
  // No outline was lost.
  CHECK(!contains(reply, "is missing"));
  CHECK(!contains(reply, "could not be built"));
  return reply;
}

// Synthetic, written for MitCad (MIT): the text of
// core/pcb/testdata/arc_joint.kicad_pcb.
const char* const kArcJoint = R"((kicad_pcb
	(version 20240108)
	(generator "mitcad-test")
	(general
		(thickness 1.6)
	)
	(paper "A4")
	(title_block
		(title "Arc joint")
		(comment 1 "Synthetic test board written for MitCad; MIT licence")
		(comment 2 "A straight track, an arc track bending it by 60 degrees, a straight track after it")
	)
	(layers
		(0 "F.Cu" signal)
		(31 "B.Cu" signal)
		(44 "Edge.Cuts" user)
	)
	(net 0 "")
	(net 1 "/BEND")
	(gr_rect
		(start 21 20)
		(end 29 25)
		(stroke (width 0.1) (type default))
		(fill no)
		(layer "Edge.Cuts")
	)
	(segment (start 24 21) (end 28 21) (width 0.2) (layer "F.Cu") (net 1))
	(arc (start 24 21) (mid 23.6 21.10718) (end 23.30718 21.4) (width 0.2) (layer "F.Cu") (net 1))
	(segment (start 22.05718 23.565064) (end 23.30718 21.4) (width 0.2) (layer "F.Cu") (net 1))
)
)";

void arc_joint() {
  const std::filesystem::path file = board_file("arc-joint", kArcJoint);
  rust::Box<mitcad::Document> document = mitcad::new_document();
  insert(*document, file, R"(, "copper": true)");
  const std::vector<Body> all = bodies(*document);
  CHECK(named(all, "Copper bottom").empty());
  // The reported area is given to four decimals.
  const double area = volume_of(*document, all, "Copper top") / kCopper;
  near("top copper area (mm2)", area, 1.4990, 5.0e-4);
  std::error_code ignored;
  std::filesystem::remove_all(file.parent_path(), ignored);
}

const char* const kDrilled = R"((kicad_pcb (version 20240108)
  (general (thickness 1.6))
  (gr_rect (start 0 0) (end 10 10) (layer "Edge.Cuts"))
  (via (at 5 5) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net 1))
  (segment (start 5 5) (end 8 5) (width 0.25) (layer "F.Cu") (net 1))
  (gr_line (start 3.5 5) (end 6.5 5) (stroke (width 0.15) (type default)) (layer "F.SilkS"))
)
)";

void drilled() {
  const std::filesystem::path file = board_file("drilled", kDrilled);
  rust::Box<mitcad::Document> document = mitcad::new_document();
  insert(*document, file, R"(, "holes": "all", "copper": true, "silkscreen": true)");
  const std::vector<Body> all = bodies(*document);
  // The board (the one other body): its 0.3 mm hole.
  std::vector<Body> board;
  for (const Body& body : all) {
    if (body.name.rfind("Copper", 0) != 0 && body.name.rfind("Silkscreen", 0) != 0) {
      board.push_back(body);
    }
  }
  CHECK(board.size() == 1);
  if (board.size() == 1) {
    near("board (mm3)", volume_of(*document, board, board.front().name), (100.0 - kPi * 0.0225) * 1.6, 1.0e-4);
  }
  // The via's disk and the track, less the hole (the exact areas: the
  // track's band outside the disk is its length less the chord integral
  // of the disk across the band).
  near("top copper (mm3)", volume_of(*document, all, "Copper top"), 0.913831683 * kCopper, 1.0e-6);
  // The via's ring.
  near("bottom copper (mm3)", volume_of(*document, all, "Copper bottom"), kPi * (0.09 - 0.0225) * kCopper, 1.0e-6);
  // The line less the hole across it: two pieces of one body.
  near("top silkscreen (mm3)", volume_of(*document, all, "Silkscreen top"), 0.424623942 * kSilkscreen, 1.0e-6);
  const std::vector<Body> silkscreen = named(all, "Silkscreen");
  CHECK(silkscreen.size() == 1);
  for (const Body& body : silkscreen) {
    std::printf("%s (%s): appearance %s\n", body.name.c_str(), body.uid.c_str(), body.appearance.c_str());
    CHECK(body.appearance == "paint_white");
  }
  std::error_code ignored;
  std::filesystem::remove_all(file.parent_path(), ignored);
}

// The board file's S-expressions, read only as far as the pads need: a
// word or quoted text (`atom`), or a list of items.
struct Node {
  bool list = false;
  std::string atom;
  std::vector<Node> items;

  // The first list among its items that begins with `head`.
  const Node* child(const std::string& head) const {
    for (const Node& item : items) {
      if (item.list && !item.items.empty() && !item.items.front().list && item.items.front().atom == head) {
        return &item;
      }
    }
    return nullptr;
  }

  std::string word(std::size_t i) const { return i < items.size() && !items[i].list ? items[i].atom : std::string(); }

  double number(std::size_t i, double fallback) const {
    const std::string text = word(i);
    if (text.empty()) {
      return fallback;
    }
    try {
      return std::stod(text);
    } catch (const std::exception&) {
      return fallback;
    }
  }
};

// Reads the item at `at` of `text`; `at` moves past it.
Node parse_node(const std::string& text, std::size_t& at) {
  const auto space = [&] {
    while (at < text.size() && (text[at] == ' ' || text[at] == '\t' || text[at] == '\r' || text[at] == '\n')) {
      ++at;
    }
  };
  space();
  Node node;
  if (at >= text.size()) {
    return node;
  }
  if (text[at] == '(') {
    node.list = true;
    ++at;
    space();
    while (at < text.size() && text[at] != ')') {
      node.items.push_back(parse_node(text, at));
      space();
    }
    ++at;
  } else if (text[at] == '"') {
    ++at;
    while (at < text.size() && text[at] != '"') {
      if (text[at] == '\\' && at + 1 < text.size()) {
        ++at;
      }
      node.atom += text[at++];
    }
    ++at;
  } else {
    while (at < text.size() && text[at] != ' ' && text[at] != '\t' && text[at] != '\r' && text[at] != '\n' &&
           text[at] != '(' && text[at] != ')') {
      node.atom += text[at++];
    }
  }
  return node;
}

using Point2 = std::array<double, 2>;

// The file's rotation by `degrees` (its y points down: counter-clockwise
// as the board is seen), as core/pcb's `file_rotation`.
Point2 file_rotation(double degrees, Point2 p) {
  const double turn = degrees * kPi / 180.0;
  const double c = std::cos(turn);
  const double s = std::sin(turn);
  return {c * p[0] + s * p[1], -s * p[0] + c * p[1]};
}

// A pad with copper: its name (`C15-1`), its side and points on its copper
// (board coordinates, y up).
struct PadPoints {
  std::string name;
  bool top = false;
  bool bottom = false;
  std::vector<Point2> points;
};

// A drilled hole, as a circle around it.
struct Hole {
  Point2 center;
  double radius = 0.0;
};

// The solids of a body, each with its box and classifier.
class Solids {
public:
  explicit Solids(const TopoDS_Shape& shape) {
    for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
      Bnd_Box box;
      BRepBndLib::Add(it.Current(), box);
      boxes_.push_back(box);
      classifiers_.push_back(std::make_unique<BRepClass3d_SolidClassifier>(it.Current()));
      all_.Add(box);
    }
  }

  // Whether the point lies inside one of the solids.
  bool holds(const gp_Pnt& p) const {
    for (std::size_t i = 0; i < boxes_.size(); ++i) {
      if (boxes_[i].IsOut(p)) {
        continue;
      }
      classifiers_[i]->Perform(p, 1.0e-7);
      if (classifiers_[i]->State() == TopAbs_IN) {
        return true;
      }
    }
    return false;
  }

  // The middle of the body's height (mm).
  double middle_z() const {
    if (all_.IsVoid()) {
      return 0.0;
    }
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    all_.Get(x0, y0, z0, x1, y1, z1);
    return (z0 + z1) / 2.0;
  }

  std::size_t count() const { return boxes_.size(); }

private:
  std::vector<Bnd_Box> boxes_;
  std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>> classifiers_;
  Bnd_Box all_;
};

// The pads with copper of the board `root` and every hole drilled through
// it, in board coordinates (y up, from the place origin when the file
// sets one), as core/pcb reads them: a pad's position is in its
// footprint's frame, turned by the footprint; its rotation is on the board.
void board_pads(const Node& root, std::vector<PadPoints>& pads, std::vector<Hole>& holes) {
  Point2 origin{0.0, 0.0};
  if (const Node* setup = root.child("setup")) {
    if (const Node* aux = setup->child("aux_axis_origin")) {
      origin = {aux->number(1, 0.0), aux->number(2, 0.0)};
    }
  }
  const auto to_board = [&](Point2 file) { return Point2{file[0] - origin[0], -(file[1] - origin[1])}; };
  const auto copper_layer = [](const Node* layers, const char* side) {
    if (layers == nullptr) {
      return false;
    }
    for (std::size_t i = 1; i < layers->items.size(); ++i) {
      const std::string layer = layers->word(i);
      if (layer == side || layer == "*.Cu" || layer == "F&B.Cu") {
        return true;
      }
    }
    return false;
  };
  for (const Node& item : root.items) {
    if (!item.list || item.word(0) != "via") {
      continue;
    }
    const Node* at = item.child("at");
    const Node* drill = item.child("drill");
    if (at != nullptr && drill != nullptr) {
      holes.push_back({to_board({at->number(1, 0.0), at->number(2, 0.0)}), drill->number(1, 0.0) / 2.0});
    }
  }
  for (const Node& footprint : root.items) {
    if (!footprint.list || (footprint.word(0) != "footprint" && footprint.word(0) != "module")) {
      continue;
    }
    const Node* at = footprint.child("at");
    const Point2 position{at ? at->number(1, 0.0) : 0.0, at ? at->number(2, 0.0) : 0.0};
    const double angle = at ? at->number(3, 0.0) : 0.0;
    std::string reference;
    for (const Node& part : footprint.items) {
      if (part.list && ((part.word(0) == "property" && part.word(1) == "Reference") ||
                        (part.word(0) == "fp_text" && part.word(1) == "reference"))) {
        reference = part.word(2);
      }
    }
    for (const Node& pad : footprint.items) {
      if (!pad.list || pad.word(0) != "pad") {
        continue;
      }
      const Node* pad_at = pad.child("at");
      const Point2 local{pad_at ? pad_at->number(1, 0.0) : 0.0, pad_at ? pad_at->number(2, 0.0) : 0.0};
      const double pad_angle = pad_at ? pad_at->number(3, 0.0) : 0.0;
      // A point of the pad's own frame on the board.
      const auto place = [&](Point2 own) {
        const Point2 turned = file_rotation(pad_angle - angle, own);
        const Point2 in_footprint = file_rotation(angle, {local[0] + turned[0], local[1] + turned[1]});
        return to_board({position[0] + in_footprint[0], position[1] + in_footprint[1]});
      };
      if (const Node* drill = pad.child("drill")) {
        double radius = 0.0;
        for (std::size_t i = 1; i < drill->items.size(); ++i) {
          radius = std::max(radius, drill->number(i, 0.0) / 2.0);
        }
        Point2 offset{0.0, 0.0};
        if (const Node* off = drill->child("offset")) {
          offset = {off->number(1, 0.0), off->number(2, 0.0)};
        }
        holes.push_back({place(offset), radius});
      }
      if (pad.word(2) == "np_thru_hole") {
        continue;
      }
      PadPoints found;
      found.name = reference + "-" + pad.word(1);
      found.top = copper_layer(pad.child("layers"), "F.Cu");
      found.bottom = copper_layer(pad.child("layers"), "B.Cu");
      const Node* size = pad.child("size");
      const double hx = size ? size->number(1, 0.0) / 2.0 : 0.0;
      const double hy = size ? size->number(2, 0.0) / 2.0 : 0.0;
      if ((!found.top && !found.bottom) || hx <= 0.0 || hy <= 0.0) {
        continue;
      }
      // Its middle and four points 0.4 of the way to its corners: inside
      // every pad shape the file has (a rounded rectangle's rounding is at
      // most half its smaller side, a circle's radius is half its size).
      for (const Point2 own : {Point2{0.0, 0.0}, Point2{0.4 * hx, 0.4 * hy}, Point2{-0.4 * hx, 0.4 * hy},
                               Point2{-0.4 * hx, -0.4 * hy}, Point2{0.4 * hx, -0.4 * hy}}) {
        found.points.push_back(place(own));
      }
      pads.push_back(found);
    }
  }
}

// Each pad's points that no hole drills away, tested against the copper
// body of each side the pad is on; returns how many pads hold.
std::size_t pads_held(const std::vector<PadPoints>& pads, const std::vector<Hole>& holes, const Solids* top,
                      const Solids* bottom) {
  std::size_t held = 0;
  std::size_t printed = 0;
  for (const PadPoints& pad : pads) {
    bool all = true;
    std::size_t tested = 0;
    for (int layer = 0; layer < 2; ++layer) {
      const bool on = layer == 0 ? pad.top : pad.bottom;
      if (!on) {
        continue;
      }
      const Solids* solids = layer == 0 ? top : bottom;
      for (const Point2& p : pad.points) {
        const bool in_hole = std::any_of(holes.begin(), holes.end(), [&](const Hole& hole) {
          return std::hypot(p[0] - hole.center[0], p[1] - hole.center[1]) <= hole.radius + 0.02;
        });
        if (in_hole) {
          continue;
        }
        ++tested;
        if (solids == nullptr || !solids->holds(gp_Pnt(p[0], p[1], solids->middle_z()))) {
          all = false;
          if (printed++ < 40) {
            std::printf("pad %s: no %s copper at (%.4f, %.4f)\n", pad.name.c_str(), layer == 0 ? "top" : "bottom",
                        p[0], p[1]);
          }
        }
      }
    }
    if (tested == 0) {
      std::printf("pad %s: every point drilled away\n", pad.name.c_str());
      all = false;
    }
    if (all) {
      ++held;
    }
  }
  return held;
}

void reported_board(const std::string& path) {
  std::ifstream in(std::filesystem::path(path), std::ios::binary);
  CHECK(static_cast<bool>(in));
  std::stringstream text;
  text << in.rdbuf();
  const std::string board = text.str();
  std::size_t at = 0;
  const Node root = parse_node(board, at);
  std::vector<PadPoints> pads;
  std::vector<Hole> holes;
  board_pads(root, pads, holes);
  const auto on_top = static_cast<std::size_t>(std::count_if(pads.begin(), pads.end(), [](const PadPoints& p) {
    return p.top;
  }));
  const auto on_bottom = static_cast<std::size_t>(std::count_if(pads.begin(), pads.end(), [](const PadPoints& p) {
    return p.bottom;
  }));
  std::printf("pads with copper: %zu (top %zu, bottom %zu), holes %zu\n", pads.size(), on_top, on_bottom,
              holes.size());
  CHECK(pads.size() == 273);
  CHECK(on_top == 116);
  CHECK(on_bottom == 157);

  rust::Box<mitcad::Document> document = mitcad::new_document();
  const auto start = std::chrono::steady_clock::now();
  const std::string reply =
      run(*document, R"({"cmd": "insert_board", "path": ")" + std::filesystem::path(path).generic_string() +
                         R"(", "holes": "all", "copper": true, "silkscreen": true})");
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("insert_board took %.1f s\n", seconds);
  CHECK(contains(reply, R"("component")"));
  const std::size_t messages = reply.find(R"("messages")");
  std::printf("messages: %s\n", messages == std::string::npos ? "none" : reply.substr(messages, 4000).c_str());
  // No layer is left out, none misses outlines.
  CHECK(!contains(reply, "is missing"));
  CHECK(!contains(reply, "could not be built"));
  // The answer always lists the layers left out: an empty list.
  const std::size_t left_out = reply.find(R"("layers_left_out")");
  CHECK(left_out != std::string::npos);
  if (left_out != std::string::npos) {
    std::string list;
    for (std::size_t i = left_out + 17; i < reply.size() && reply[i] != ']'; ++i) {
      if (reply[i] != ' ' && reply[i] != ':') {
        list += reply[i];
      }
    }
    std::printf("layers left out: %s]\n", list.c_str());
    CHECK(list == "[");
  }

  const std::vector<Body> all = bodies(*document);
  const double top_area = volume_of(*document, all, "Copper top") / kCopper;
  const double bottom_area = volume_of(*document, all, "Copper bottom") / kCopper;
  // The areas the reader's outlines cover, united (about 197.04 mm² on
  // the top and 145.18 mm² on the bottom, the ticket's "about 197" and
  // "about 145"), less the holes of the 87 vias, which go through both
  // sides' copper: 81 of 0.3 mm and 6 of 0.4 mm, 6.480 mm². The board has
  // no text on copper (its texts are on the silkscreen, fabrication and
  // mask layers), so the board texts do not change these. Within
  // 0.05 mm², less than the smallest pad or a short piece of track.
  near("top copper area (mm2)", top_area, 190.557, 0.05);
  near("bottom copper area (mm2)", bottom_area, 138.700, 0.05);

  std::unique_ptr<Solids> top;
  std::unique_ptr<Solids> bottom;
  for (const Body& body : all) {
    if (body.name == "Copper top" || body.name == "Copper bottom") {
      const auto shape = document->body_shape(body.uid);
      if (shape) {
        (body.name == "Copper top" ? top : bottom) = std::make_unique<Solids>(shape->occt());
      }
    }
  }
  CHECK(top != nullptr);
  CHECK(bottom != nullptr);
  if (top && bottom) {
    std::printf("copper solids: top %zu, bottom %zu\n", top->count(), bottom->count());
  }
  const std::size_t held = pads_held(pads, holes, top.get(), bottom.get());
  std::printf("pads with their copper: %zu of %zu\n", held, pads.size());
  CHECK(held == pads.size());

  const std::vector<Body> silkscreen = named(all, "Silkscreen");
  CHECK(!silkscreen.empty());
  for (const Body& body : silkscreen) {
    std::printf("%s (%s): appearance %s\n", body.name.c_str(), body.uid.c_str(), body.appearance.c_str());
    CHECK(body.appearance == "paint_white");
  }

  // The markings (mitcad#3192). The four logos, footprints that are only
  // artwork on the bottom's solder mask (no pads, model or courtyard),
  // make no components and no line about a missing body.
  CHECK(!contains(reply, "LOGO"));
  // Each side's solder mask artwork is one gold body of its own: the
  // board's squares on the top's, the logos on the bottom's.
  const auto shape_of = [&](const char* name) -> std::unique_ptr<Solids> {
    const std::vector<Body> found = named(all, name);
    CHECK(found.size() == 1);
    for (const Body& body : found) {
      std::printf("%s (%s): appearance %s\n", body.name.c_str(), body.uid.c_str(), body.appearance.c_str());
      CHECK(body.appearance == "gold_polished");
      const auto shape = document->body_shape(body.uid);
      CHECK(shape != nullptr);
      if (shape) {
        CHECK(BRepCheck_Analyzer(shape->occt()).IsValid());
        return std::make_unique<Solids>(shape->occt());
      }
    }
    return nullptr;
  };
  const std::unique_ptr<Solids> mask_top = shape_of("Mask openings top");
  const std::unique_ptr<Solids> mask_bottom = shape_of("Mask openings bottom");
  CHECK(mask_top != nullptr);
  // LOGO1's ring, 0.75 mm in radius and 0.15 mm wide about (149.4, -98.6):
  // a point on its left side, in the bottom's mask artwork.
  if (mask_bottom) {
    const bool ring = mask_bottom->holds(gp_Pnt(149.4 - 0.75, -98.6, -kCopper - kMask / 2.0));
    std::printf("LOGO1's ring in the bottom's mask artwork: %s\n", ring ? "yes" : "NO");
    CHECK(ring);
  }
  // The board's title, StickHub, on the bottom's silkscreen about
  // (147.25, -82.5), 1.8 mm high: its letters in the bottom's silkscreen
  // body, which is one.
  const std::vector<Body> bottom_silkscreen = named(all, "Silkscreen bottom");
  CHECK(bottom_silkscreen.size() == 1);
  if (bottom_silkscreen.size() == 1) {
    const auto shape = document->body_shape(bottom_silkscreen.front().uid);
    CHECK(shape != nullptr);
    if (shape) {
      const Solids ink(shape->occt());
      std::size_t hits = 0;
      for (int i = -25; i <= 25; ++i) {
        for (int j = -6; j <= 6; ++j) {
          if (ink.holds(gp_Pnt(147.25 + 0.2 * i, -82.5 + 0.2 * j, -kCopper - kSilkscreen / 2.0))) {
            ++hits;
          }
        }
      }
      std::printf("the title's points in the bottom's silkscreen: %zu of %d\n", hits, 51 * 13);
      CHECK(hits > 20);
    }
  }
}

// The whole number after each `"key":` of a JSON text that has one there
// (-1 when none has).
long number_field(const std::string& text, const std::string& key) {
  const std::string start = "\"" + key + "\":";
  for (std::size_t at = text.find(start); at != std::string::npos; at = text.find(start, at + 1)) {
    const std::size_t from = at + start.size();
    if (from < text.size() && text[from] >= '0' && text[from] <= '9') {
      return std::stol(text.substr(from));
    }
  }
  return -1;
}

// How many times `part` occurs in `text`.
std::size_t occurrences(const std::string& text, const std::string& part) {
  std::size_t count = 0;
  for (std::size_t at = text.find(part); at != std::string::npos; at = text.find(part, at + part.size())) {
    ++count;
  }
  return count;
}

// Whether the point lies inside a solid of the body's shape.
bool inside(const TopoDS_Shape& shape, const gp_Pnt& point) {
  for (TopExp_Explorer solids(shape, TopAbs_SOLID); solids.More(); solids.Next()) {
    BRepClass3d_SolidClassifier classifier(solids.Current(), point, 1.0e-7);
    if (classifier.State() == TopAbs_IN) {
      return true;
    }
  }
  return false;
}

// The board's design coordinates (the file's x and y negated, mm) of the
// points checked, from the file's fills: in the pour only (no pad, via,
// track, drawn item or other fill of the side can reach them) and just
// inside a hole of the pour (0.03 mm from its edge, so in the clearance
// round another net's copper).
struct Probe {
  double x;
  double y;
};

const Probe kTopPour[] = {{158.2195, -94.2500}, {141.7805, -95.8085}, {154.8455, -92.7453}};
const Probe kTopClearances[] = {{147.0029, -87.2266}};
const Probe kBottomPour[] = {{158.2195, -90.2645}, {141.7805, -89.4965}, {150.0000, -119.9695}};
const Probe kBottomClearances[] = {
    {146.2127, -88.9662}, {151.9576, -85.3611}, {143.2091, -104.8245}, {145.8295, -107.6500}};

// The copper body of a side: valid, its area at least `least` (mm²), the
// pour's points in it and the clearances' points not.
template <std::size_t P, std::size_t C>
void side(const mitcad::Document& document, const std::vector<Body>& all, const char* name, double z,
          double least, const Probe (&pour)[P], const Probe (&clearances)[C]) {
  const double area = volume_of(document, all, name) / kCopper;
  std::printf("%s area (mm2): %.4f, at least %.1f\n", name, area, least);
  CHECK(area >= least);
  const std::vector<Body> found = named(all, name);
  if (found.size() != 1) {
    return;
  }
  const auto shape = document.body_shape(found.front().uid);
  if (!shape) {
    return;
  }
  for (const Probe& p : pour) {
    const bool in = inside(shape->occt(), gp_Pnt(p.x, p.y, z));
    std::printf("%s: pour point (%.4f, %.4f) %s\n", name, p.x, p.y, in ? "in" : "NOT in");
    CHECK(in);
  }
  for (const Probe& p : clearances) {
    const bool in = inside(shape->occt(), gp_Pnt(p.x, p.y, z));
    std::printf("%s: clearance point (%.4f, %.4f) %s\n", name, p.x, p.y, in ? "IN" : "not in");
    CHECK(!in);
  }
}

void reported(const std::string& file) {
  if (file.empty() || !std::filesystem::is_regular_file(file)) {
    std::fprintf(stderr, "board_layers reported: no board file %s\n", file.c_str());
    ++failures;
    return;
  }
  rust::Box<mitcad::Document> document = mitcad::new_document();
  const std::string reply = insert(*document, std::filesystem::path(file), R"(, "holes": "all", "copper": true)");
  // The board's own occurrence and one of each footprint's component.
  const std::size_t components = occurrences(reply, "\"occurrence\":");
  std::printf("components: %zu, holes: %ld\n", components > 0 ? components - 1 : 0, number_field(reply, "holes"));
  // The board's own occurrence and 89 components: its 93 parts less the
  // four logos, footprints that only draw artwork on the solder mask
  // (mitcad#3192).
  CHECK(components == 90);
  CHECK(number_field(reply, "holes") == 88);
  CHECK(contains(reply, R"("layers_left_out":[])"));
  CHECK(!contains(reply, "copper of the board's"));
  const std::vector<Body> all = bodies(*document);
  side(*document, all, "Copper top", 1.6 + kCopper / 2.0, 253.0, kTopPour, kTopClearances);
  side(*document, all, "Copper bottom", -kCopper / 2.0, 364.0, kBottomPour, kBottomClearances);
}

// mitcad#3193: the stand-ins and the parts left out of the bill of
// materials on the reported board.

// Every JSON object ({…}, nested ones too) of a JSON text, in order.
std::vector<std::string> json_objects(const std::string& text) {
  std::vector<std::string> out;
  std::vector<std::size_t> open;
  bool quoted = false;
  for (std::size_t i = 0; i < text.size(); ++i) {
    const char c = text[i];
    if (quoted) {
      if (c == '\\') {
        ++i;
      } else if (c == '"') {
        quoted = false;
      }
    } else if (c == '"') {
      quoted = true;
    } else if (c == '{') {
      open.push_back(i);
    } else if (c == '}' && !open.empty()) {
      out.push_back(text.substr(open.back(), i - open.back() + 1));
      open.pop_back();
    }
  }
  return out;
}

// The raw text of the first `"key":` value of a JSON object (a string with
// its quotes), up to the next comma, `]` or `}` outside a string.
std::string raw_field(const std::string& object, const std::string& key) {
  const std::string start = "\"" + key + "\":";
  const std::size_t at = object.find(start);
  if (at == std::string::npos) {
    return {};
  }
  std::string out;
  bool quoted = false;
  for (std::size_t i = at + start.size(); i < object.size(); ++i) {
    const char c = object[i];
    if (!quoted && (c == ',' || c == '}' || c == ']')) {
      break;
    }
    if (c == '"' && (i == 0 || object[i - 1] != '\\')) {
      quoted = !quoted;
    }
    out += c;
  }
  return out;
}

// The objects of a JSON text whose `key` is the string `value`.
std::vector<std::string> objects_named(const std::string& text, const std::string& key, const std::string& value) {
  std::vector<std::string> out;
  for (const std::string& object : json_objects(text)) {
    if (raw_field(object, key) == "\"" + value + "\"") {
      out.push_back(object);
    }
  }
  return out;
}

// The JSON array that is the value of `"key":` in a JSON text, empty when
// there is none.
std::string json_array(const std::string& text, const std::string& key) {
  const std::size_t at = text.find("\"" + key + "\":[");
  if (at == std::string::npos) {
    return {};
  }
  const std::size_t from = text.find('[', at);
  int depth = 0;
  bool quoted = false;
  for (std::size_t i = from; i < text.size(); ++i) {
    const char c = text[i];
    if (quoted) {
      if (c == '\\') {
        ++i;
      } else if (c == '"') {
        quoted = false;
      }
    } else if (c == '"') {
      quoted = true;
    } else if (c == '[') {
      ++depth;
    } else if (c == ']' && --depth == 0) {
      return text.substr(from, i - from + 1);
    }
  }
  return {};
}

// The component (its raw uid) named `name` in insert_board's answer, empty
// when none is.
std::string component_in(const std::string& reply, const std::string& name) {
  const std::vector<std::string> found = objects_named(json_array(reply, "components"), "name", name);
  return found.empty() ? std::string() : raw_field(found.front(), "component");
}

// How many footprints of the bill of materials of the board `root` in
// `folder` have a model in the board's folder (`${KIPRJMOD}`) whose file is
// there.
std::size_t project_modeled(const Node& root, const std::filesystem::path& folder) {
  const std::string variable = "${KIPRJMOD}/";
  std::size_t count = 0;
  for (const Node& footprint : root.items) {
    if (!footprint.list || footprint.word(0) != "footprint") {
      continue;
    }
    bool part = true;
    bool modeled = false;
    for (const Node& item : footprint.items) {
      if (!item.list) {
        continue;
      }
      if (item.word(0) == "attr") {
        for (std::size_t i = 1; i < item.items.size(); ++i) {
          if (item.word(i) == "board_only" || item.word(i) == "exclude_from_bom") {
            part = false;
          }
        }
      }
      if (item.word(0) == "model" && item.word(1).rfind(variable, 0) == 0 && item.child("hide") == nullptr &&
          std::filesystem::is_regular_file(folder / item.word(1).substr(variable.size()))) {
        modeled = true;
      }
    }
    if (part && modeled) {
      ++count;
    }
  }
  return count;
}

// The extent (dx, dy, dz) of the bodies of the component `component` (a
// raw uid), in its own coordinates; how many bodies it has.
std::size_t component_extent(const mitcad::Document& document, const std::string& component,
                             std::array<double, 3>& extent) {
  const std::string text(document.query(R"({"query": "bodies"})"));
  Bnd_Box box;
  std::size_t count = 0;
  for (const std::string& object : json_objects(text)) {
    if (raw_field(object, "component") != component) {
      continue;
    }
    const std::string uid = raw_field(object, "uid");
    if (uid.size() < 2) {
      continue;
    }
    const auto shape = document.body_shape(uid.substr(1, uid.size() - 2));
    if (shape) {
      BRepBndLib::AddOptimal(shape->occt(), box, false, false);
      ++count;
    }
  }
  extent = {0.0, 0.0, 0.0};
  if (!box.IsVoid()) {
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    extent = {x1 - x0, y1 - y0, z1 - z0};
  }
  return count;
}

// A block 6 × 6 × 10 mm written as a STEP file at `file`, made through the
// document API (a stand-in for a library's 3D model: no third-party
// model is used).
void write_block_step(const std::filesystem::path& file) {
  std::filesystem::create_directories(file.parent_path());
  rust::Box<mitcad::Document> document = mitcad::new_document();
  run(*document, R"({"cmd": "sketch.create"})");
  run(*document, R"({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-3, -3], "width": 6, "height": 6})");
  run(*document, R"({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": )"
                 R"("r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}], "extent": {"type": "distance", )"
                 R"("distance": 10}, "operation": "new_body"}})");
  run(*document, R"({"cmd": "export", "path": ")" + file.generic_string() + R"(", "bodies": ["F2.b0"]})");
  CHECK(std::filesystem::is_regular_file(file));
}

// The path of the STEP file beside the first model of the footprint whose
// reference is `reference` in the board `root`, its `${KISYS3DMOD}` the
// folder `models`; empty when it has none of that variable.
std::filesystem::path library_step(const Node& root, const std::string& reference,
                                   const std::filesystem::path& models) {
  const std::string variable = "${KISYS3DMOD}/";
  for (const Node& footprint : root.items) {
    if (!footprint.list || footprint.word(0) != "footprint") {
      continue;
    }
    bool named = false;
    const Node* model = nullptr;
    for (const Node& item : footprint.items) {
      if (!item.list) {
        continue;
      }
      if (item.word(0) == "property" && item.word(1) == "Reference" && item.word(2) == reference) {
        named = true;
      }
      if (item.word(0) == "model" && model == nullptr) {
        model = &item;
      }
    }
    if (named && model != nullptr && model->word(1).rfind(variable, 0) == 0) {
      std::filesystem::path path = models / model->word(1).substr(variable.size());
      path.replace_extension(".step");
      return path;
    }
  }
  return {};
}

// The z row of the placement of the component named `name` (its turn of
// +z along z, and its z), from the instances query; false without one.
bool z_row(const mitcad::Document& document, const std::string& name, double& zz, double& z) {
  const std::string text(document.query(R"({"query": "instances"})"));
  for (const std::string& object : objects_named(text, "component_name", name)) {
    const std::size_t at = object.find(R"("transform":)");
    if (at == std::string::npos) {
      continue;
    }
    std::vector<double> numbers;
    const char* p = object.c_str() + at + 12;
    while (*p != '\0' && numbers.size() < 16) {
      if (*p == '-' || (*p >= '0' && *p <= '9')) {
        char* end = nullptr;
        const double value = std::strtod(p, &end);
        if (end == p) {
          ++p;
          continue;
        }
        numbers.push_back(value);
        p = end;
      } else {
        ++p;
      }
    }
    if (numbers.size() == 16) {
      zz = numbers[10];
      z = numbers[11];
      return true;
    }
  }
  return false;
}

//   reported_stand_ins <board> <models folder>: the reporter's board
//     without its zone fills (core/tests/board-layers-reported-board-test.cmake,
//     run with KISYS3DMOD set to the models folder), inserted with the
//     copper off:
//     - with the stand-ins off: no box and no component of a footprint
//       without a model that can be read (J1, the plug made of the board's
//       edge copper, and H1, a plain hole), every component made of its
//       model, the board with its holes;
//     - with the stand-ins on: J1 and H1 stand in, H1 1 mm high of its
//       4 × 1.5 mm slot (its pad's extent; no courtyard or outline), not
//       4 × 4; C38 (left out of the bill of materials) absent;
//     - with the parts left out of the bill of materials, a STEP model of
//       C38's library path in the models folder: C38 comes in with it,
//       turned over at the board's bottom face, its BOM Structure
//       Reference with no quantity; the model unreadable, it stays out.
void reported_stand_ins(const std::string& path, const std::string& models) {
  std::ifstream in(std::filesystem::path(path), std::ios::binary);
  CHECK(static_cast<bool>(in));
  std::stringstream text;
  text << in.rdbuf();
  std::size_t at = 0;
  const Node root = parse_node(text.str(), at);
  const std::string board = std::filesystem::path(path).generic_string();
  const auto insert_with = [&](mitcad::Document& document, const std::string& options) {
    const std::string reply = run(document, R"({"cmd": "insert_board", "path": ")" + board + "\"" + options + "}");
    const std::size_t messages = reply.find(R"("messages")");
    std::printf("insert_board%s: %s\n", options.c_str(),
                messages == std::string::npos ? reply.c_str() : reply.substr(0, messages).c_str());
    return reply;
  };

  // Stand-ins off: only the footprints whose models are read.
  {
    rust::Box<mitcad::Document> document = mitcad::new_document();
    const std::string reply = insert_with(*document, R"(, "copper": false, "stand_ins": false)");
    CHECK(number_field(reply, "boxes") == 0);
    CHECK(number_field(reply, "holes") > 0);
    CHECK(contains(reply, R"("stand_ins":false)"));
    CHECK(component_in(reply, "J1").empty());
    CHECK(component_in(reply, "H1").empty());
    CHECK(component_in(reply, "C38").empty());
    CHECK(contains(reply, "stand-ins are off, so it does not come in"));
    const std::vector<std::string> components = json_objects(json_array(reply, "components"));
    std::size_t modeled = 0;
    for (const std::string& component : components) {
      std::array<double, 3> extent{};
      if (component_extent(*document, raw_field(component, "component"), extent) > 0) {
        ++modeled;
      }
    }
    // The models beside the board come in (more where a library is
    // installed).
    const std::size_t expected = project_modeled(root, std::filesystem::path(path).parent_path());
    std::printf("stand-ins off: %zu components, %zu with model bodies, %zu with a model beside the board\n",
                components.size(), modeled, expected);
    CHECK(expected > 0);
    CHECK(components.size() >= expected);
    CHECK(modeled == components.size());
    CHECK(contains(reply, R"("bodies":[")"));
  }

  // Stand-ins on (the default): J1 and H1 stand in, H1 of its slot.
  {
    rust::Box<mitcad::Document> document = mitcad::new_document();
    const std::string reply = insert_with(*document, R"(, "copper": false)");
    CHECK(number_field(reply, "boxes") > 0);
    CHECK(!component_in(reply, "J1").empty());
    CHECK(component_in(reply, "C38").empty());
    const std::string h1 = component_in(reply, "H1");
    CHECK(!h1.empty());
    std::array<double, 3> extent{};
    const std::size_t bodies = h1.empty() ? 0 : component_extent(*document, h1, extent);
    std::printf("H1: %zu body, %.4f x %.4f x %.4f mm\n", bodies, extent[0], extent[1], extent[2]);
    CHECK(bodies == 1);
    const double longer = std::max(extent[0], extent[1]);
    const double shorter = std::min(extent[0], extent[1]);
    CHECK(std::abs(longer - 4.0) < 0.01);
    CHECK(std::abs(shorter - 1.5) < 0.01);
    CHECK(std::abs(extent[2] - 1.0) < 0.01);
  }

  // The parts left out of the bill of materials: C38 with a readable model.
  const std::filesystem::path step = library_step(root, "C38", std::filesystem::path(models));
  std::printf("C38's model: %s\n", step.generic_string().c_str());
  CHECK(!step.empty());
  if (step.empty()) {
    return;
  }
  write_block_step(step);
  {
    rust::Box<mitcad::Document> document = mitcad::new_document();
    const std::string reply = insert_with(*document, R"(, "copper": false, "bom_excluded": true)");
    const std::string c38 = component_in(reply, "C38");
    CHECK(!c38.empty());
    std::array<double, 3> extent{};
    const std::size_t bodies = c38.empty() ? 0 : component_extent(*document, c38, extent);
    std::printf("C38: %zu body, %.4f x %.4f x %.4f mm\n", bodies, extent[0], extent[1], extent[2]);
    CHECK(bodies >= 1);
    // The block, however its model is turned: 6 × 6 × 10 mm.
    const double longest = std::max({extent[0], extent[1], extent[2]});
    const double shortest = std::min({extent[0], extent[1], extent[2]});
    CHECK(std::abs(longest - 10.0) < 0.01);
    CHECK(std::abs(shortest - 6.0) < 0.01);
    double zz = 0.0;
    double z = 1.0;
    CHECK(z_row(*document, "C38", zz, z));
    std::printf("C38 placement: z turned %.4f, at z %.4f\n", zz, z);
    CHECK(zz < -0.999);
    CHECK(std::abs(z) < 1e-6);
    const std::string parts(document->query(R"({"query": "parts_list", "view": "parts"})"));
    const std::vector<std::string> rows = objects_named(parts, "name", "C38");
    CHECK(!rows.empty());
    for (const std::string& row : rows) {
      std::printf("C38's row: structure %s, quantity %s\n", raw_field(row, "bom_structure").c_str(),
                  raw_field(row, "quantity").c_str());
      CHECK(raw_field(row, "bom_structure") == "\"Reference\"");
      CHECK(raw_field(row, "quantity") == "0");
    }
  }
  // Its model unreadable: C38 stays out, stand-ins on or not.
  std::ofstream(step, std::ios::binary | std::ios::trunc) << "not a model\n";
  {
    rust::Box<mitcad::Document> document = mitcad::new_document();
    const std::string reply = insert_with(*document, R"(, "copper": false, "bom_excluded": true)");
    CHECK(component_in(reply, "C38").empty());
    CHECK(contains(reply, "C38: "));
  }
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(board_layers) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (part == "arc_joint") {
    arc_joint();
  } else if (part == "drilled") {
    drilled();
  } else if (part == "reported") {
    reported(argc > 2 ? argv[2] : "");
  } else if (part == "reported_board" && argc > 2) {
    reported_board(argv[2]);
  } else if (part == "reported_stand_ins" && argc > 3) {
    reported_stand_ins(argv[2], argv[3]);
  } else {
    std::fprintf(stderr, "usage: board_layers arc_joint|drilled|reported <board file>|reported_board "
                         "<board>|reported_stand_ins <board> <models folder>\n");
    return 2;
  }
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("board_layers %s passed\n", part.c_str());
  return 0;
}
