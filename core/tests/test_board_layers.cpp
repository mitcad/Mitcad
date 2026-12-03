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
//   reported <board file>: the board of GitHub mitcad/Mitcad#1016
//     (mitcad#3009; never committed: core/tests/board-layers-reported-test.cmake
//     unpacks it from the reported archive and passes its path), inserted
//     with all holes and the copper. Its two ground pours are zone fills
//     whose holes are joined to their outlines by cuts of no width (one
//     hole on the top, six on the bottom); read as one loop each, the top
//     copper could not be built and the whole board was refused. Now the
//     board comes in with its 93 components and 88 holes, no layer is left
//     out, both copper bodies are valid and hold at least their pour's
//     area less its holes and every drilled hole (253 mm² on the top, 364
//     mm² on the bottom), points that only the pour covers are in them and
//     points just inside the pours' holes (their clearances) are not.

#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <string>
#include <system_error>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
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
  CHECK(components == 94);
  CHECK(number_field(reply, "holes") == 88);
  CHECK(contains(reply, R"("layers_left_out":[])"));
  CHECK(!contains(reply, "copper of the board's"));
  const std::vector<Body> all = bodies(*document);
  side(*document, all, "Copper top", 1.6 + kCopper / 2.0, 253.0, kTopPour, kTopClearances);
  side(*document, all, "Copper bottom", -kCopper / 2.0, 364.0, kBottomPour, kBottomClearances);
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
  } else {
    std::fprintf(stderr, "usage: board_layers arc_joint|drilled|reported <board file>\n");
    return 2;
  }
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("board_layers %s passed\n", part.c_str());
  return 0;
}
