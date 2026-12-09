// SPDX-License-Identifier: MIT
// Two lugs bridged by Surface Loft and Blend Surface (mitcad#3822, GitHub
// mitcad/Mitcad#1321) on the reporter's design (never committed; found by
// tests/lug-bridges-reported-test.cmake), through the model and the real
// kernel. The design: Body1 (F2.b0), a lug 12 mm thick with a flat end;
// Body2 (F3.b0), its mirror image moved and stood a quarter turn up; two
// tangent Blend Curves (BlendCurve1 F6, BlendCurve2 F7) from the corners of
// Body1's flat end to Body2's, one on the lugs' start caps, one on their end
// caps. The sections are the two facing edges those corners bound: on each
// lug the edge between the flat end's face and the long side beside it.
//
// Parts (one ctest each; the second argument is the design):
//   loft: the Surface Loft the reporter tried, the two edges as sections,
//     BlendCurve1 and BlendCurve2 as rails, free ends: a new surface body of
//     one valid face whose boundary runs from each corner on the start caps
//     to the other's (and end cap to end cap: the rails' pairing, no
//     twist), its normal turning smoothly over it. A section edge the rails
//     do not meet (Body2's other edge of its flat end) is refused naming the
//     rail and the section.
//   blend: Blend Surface from Body1's edge (G1 beside its long side) to
//     Body2's (G1 beside its own): a new surface body of one valid face
//     through the four corners; with Reverse Edge Pairing the corners pair
//     the other way round.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <optional>
#include <regex>
#include <string>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

namespace fs = std::filesystem;
namespace g = mitcad::geometry;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_lug_bridges.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kOn = 1.0e-4; // mm
constexpr double kPi = 3.14159265358979323846;

const std::string kRegion = "r{c1[c2,c15],c2[c3,c1],c3[c15,c2],c15[c3,c1]}";
const std::string kFlatEnd = "side(c15[c3,c1])";
const std::string kLongSide = "side(c3[c15,c2])";
const std::string kOtherSide = "side(c1[c2,c15])";

// A face name of Body1 (F2) or of its mirror image Body2 (F3).
std::string body1(const std::string& face) { return "F2:" + face; }
std::string body2(const std::string& face) { return "F3:inst1(F2:" + face + ")"; }

std::string read_text(const fs::path& path) {
  std::ifstream in(path, std::ios::binary);
  return std::string(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
}

// The command's answer; the error's text (prefixed "error: ") when the
// model refuses it.
std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    return std::string("error: ") + error.what();
  }
}

std::string json_string(const std::string& text) {
  std::string out = "\"";
  for (const char c : text) {
    if (c == '"' || c == '\\') {
      out += '\\';
    }
    out += c;
  }
  return out + "\"";
}

// The first feature id an answer names ("F8"), not a body's.
std::string first_feature(const std::string& answer) {
  static const std::regex feature(R"re("uid":"(F[0-9]+)")re");
  std::smatch found;
  return std::regex_search(answer, found, feature) ? found[1].str() : std::string();
}

double distance(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepExtrema_DistShapeShape d(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return d.IsDone() && d.NbSolution() > 0 ? d.Value() : 1.0e9;
}

// The edge between two faces of a body and its two ends, the one on
// `cap` first; none (a failed check) when the body has no such edge.
std::optional<std::pair<gp_Pnt, gp_Pnt>> edge_ends(const g::Shape& body, const std::string& a,
                                                   const std::string& b, const std::string& cap) {
  const std::vector<int> edges = body.find_edges(g::make_edge_name(a, b));
  const std::vector<int> caps = body.find_faces(cap);
  CHECK(edges.size() == 1);
  CHECK(caps.size() == 1);
  if (edges.size() != 1 || caps.size() != 1) {
    return std::nullopt;
  }
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(body.edge(edges.front()), first, last);
  gp_Pnt p = BRep_Tool::Pnt(first);
  gp_Pnt q = BRep_Tool::Pnt(last);
  if (distance(body.face(caps.front()), p) > distance(body.face(caps.front()), q)) {
    std::swap(p, q);
  }
  return std::make_pair(p, q);
}

// The worst angle (radians) between the normals of neighbouring samples
// of a 16 x 16 grid over the face; pi where a normal vanishes.
double worst_turn(const TopoDS_Face& face) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  constexpr int n = 16;
  std::vector<gp_Vec> normals;
  for (int i = 0; i <= n; ++i) {
    for (int j = 0; j <= n; ++j) {
      gp_Pnt p;
      gp_Vec su;
      gp_Vec sv;
      surface->D1(u0 + (u1 - u0) * i / n, v0 + (v1 - v0) * j / n, p, su, sv);
      normals.push_back(su.Crossed(sv));
    }
  }
  double worst = 0.0;
  for (int i = 0; i <= n; ++i) {
    for (int j = 0; j <= n; ++j) {
      const gp_Vec& here = normals[static_cast<std::size_t>(i * (n + 1) + j)];
      if (here.Magnitude() <= 1.0e-9) {
        return kPi;
      }
      if (i < n) {
        worst = std::max(worst, here.Angle(normals[static_cast<std::size_t>((i + 1) * (n + 1) + j)]));
      }
      if (j < n) {
        worst = std::max(worst, here.Angle(normals[static_cast<std::size_t>(i * (n + 1) + j + 1)]));
      }
    }
  }
  return worst;
}

// Whether an edge of the face runs from a to b (either way).
bool joins(const TopoDS_Face& face, const gp_Pnt& a, const gp_Pnt& b) {
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(TopoDS::Edge(it.Current()), first, last);
    if (first.IsNull() || last.IsNull()) {
      continue;
    }
    const gp_Pnt p = BRep_Tool::Pnt(first);
    const gp_Pnt q = BRep_Tool::Pnt(last);
    if ((p.Distance(a) <= kOn && q.Distance(b) <= kOn) || (p.Distance(b) <= kOn && q.Distance(a) <= kOn)) {
      return true;
    }
  }
  return false;
}

struct Lugs {
  rust::Box<mitcad::Document> document;
  std::string first_edge;  // Body1's edge between its flat end and its long side
  std::string second_edge; // Body2's
  // Their ends, on the start caps and on the end caps.
  gp_Pnt first_start;
  gp_Pnt first_end;
  gp_Pnt second_start;
  gp_Pnt second_end;
};

std::optional<Lugs> open_lugs(const fs::path& design) {
  Lugs lugs{mitcad::load_document(read_text(design)), {}, {}, {}, {}, {}, {}};
  run(*lugs.document, R"({"cmd": "recompute"})");
  const auto one = lugs.document->body_shape("F2.b0");
  const auto two = lugs.document->body_shape("F3.b0");
  CHECK(one && two);
  if (!one || !two) {
    return std::nullopt;
  }
  lugs.first_edge = g::make_edge_name(body1(kFlatEnd), body1(kLongSide));
  lugs.second_edge = g::make_edge_name(body2(kFlatEnd), body2(kLongSide));
  const auto a = edge_ends(*one, body1(kFlatEnd), body1(kLongSide), body1("start(" + kRegion + ")"));
  const auto b = edge_ends(*two, body2(kFlatEnd), body2(kLongSide), body2("start(" + kRegion + ")"));
  if (!a || !b) {
    return std::nullopt;
  }
  lugs.first_start = a->first;
  lugs.first_end = a->second;
  lugs.second_start = b->first;
  lugs.second_end = b->second;
  return std::optional<Lugs>(std::move(lugs));
}

// The surface body a feature added, one valid face; none (a failed check)
// otherwise.
std::optional<TopoDS_Face> new_face(const mitcad::Document& document, const std::string& answer) {
  const std::string feature = first_feature(answer);
  CHECK(!feature.empty());
  if (feature.empty()) {
    std::fprintf(stderr, "  answer: %s\n", answer.substr(0, 400).c_str());
    return std::nullopt;
  }
  const auto body = document.body_shape(feature + ".b0");
  CHECK(static_cast<bool>(body));
  if (!body) {
    std::fprintf(stderr, "  no body of %s; answer: %s\n", feature.c_str(), answer.substr(0, 400).c_str());
    return std::nullopt;
  }
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(body->face_count() == 1);
  if (body->face_count() != 1) {
    return std::nullopt;
  }
  return body->face(0);
}

std::string loft_of(const Lugs& lugs, const std::string& second_edge) {
  return R"({"cmd": "add_feature", "def": {"type": "loft", "surface": true, "operation": "new_body",
    "tangent_edges": "merge", "sections": [
      {"type": "edges", "body": "F2.b0", "edges": [)" +
         json_string(lugs.first_edge) + R"(]},
      {"type": "edges", "body": "F3.b0", "edges": [)" +
         json_string(second_edge) + R"(]}],
    "rails": [{"feature": "F6"}, {"feature": "F7"}]}})";
}

void loft(const fs::path& design) {
  auto lugs = open_lugs(design);
  if (!lugs) {
    return;
  }
  const std::string answer = run(*lugs->document, loft_of(*lugs, lugs->second_edge));
  const auto face = new_face(*lugs->document, answer);
  if (!face) {
    return;
  }
  // The four corners on the face; the rails pair start cap with start cap.
  for (const gp_Pnt& corner : {lugs->first_start, lugs->first_end, lugs->second_start, lugs->second_end}) {
    CHECK(distance(*face, corner) <= kOn);
  }
  CHECK(joins(*face, lugs->first_start, lugs->second_start));
  CHECK(joins(*face, lugs->first_end, lugs->second_end));
  CHECK(!joins(*face, lugs->first_start, lugs->second_end));
  const double turn = worst_turn(*face);
  std::printf("lug loft: neighbouring normals at most %.3g rad apart\n", turn);
  CHECK(turn < 0.5);

  // Body2's other edge of its flat end: the rails do not meet it.
  const std::string other = g::make_edge_name(body2(kFlatEnd), body2(kOtherSide));
  const std::string refused = run(*lugs->document, loft_of(*lugs, other));
  const std::string timeline(lugs->document->query(R"({"query": "timeline"})"));
  const std::regex missed("rail [12] misses the second section by [0-9.]+ mm");
  const bool named = std::regex_search(refused, missed) || std::regex_search(timeline, missed);
  CHECK(named);
  if (!named) {
    std::fprintf(stderr, "  refused loft: %s\n", refused.substr(0, 400).c_str());
  }
}

std::string blend_of(const Lugs& lugs, bool reversed) {
  return R"({"cmd": "add_feature", "def": {"type": "blend_surface",
    "from": {"body": "F2.b0", "edges": [)" +
         json_string(lugs.first_edge) + R"(], "face": )" + json_string(body1(kLongSide)) + R"(},
    "to": {"body": "F3.b0", "edges": [)" +
         json_string(lugs.second_edge) + R"(], "face": )" + json_string(body2(kLongSide)) + R"(})" +
         (reversed ? R"(, "reverse_pairing": true)" : "") + "}}";
}

void blend(const fs::path& design) {
  auto lugs = open_lugs(design);
  if (!lugs) {
    return;
  }
  std::optional<bool> straight[2];
  for (const bool reversed : {false, true}) {
    const std::string answer = run(*lugs->document, blend_of(*lugs, reversed));
    const auto face = new_face(*lugs->document, answer);
    if (!face) {
      continue;
    }
    for (const gp_Pnt& corner : {lugs->first_start, lugs->first_end, lugs->second_start, lugs->second_end}) {
      CHECK(distance(*face, corner) <= kOn);
    }
    const bool along = joins(*face, lugs->first_start, lugs->second_start);
    const bool across = joins(*face, lugs->first_start, lugs->second_end);
    CHECK(along != across);
    straight[reversed ? 1 : 0] = along;
    std::printf("lug blend%s: start cap corners joined %s\n", reversed ? " (reversed pairing)" : "",
                along ? "to each other" : "across");
  }
  // Reverse Edge Pairing joins the corners the other way round.
  CHECK(straight[0] && straight[1] && *straight[0] != *straight[1]);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(lug_bridges) {
  const std::string part = argc > 1 ? argv[1] : "";
  const fs::path design = argc > 2 ? fs::path(argv[2]) : fs::path();
  if (design.empty() || !fs::is_regular_file(design)) {
    std::fprintf(stderr, "usage: lug_bridges loft|blend <design>\n");
    return 2;
  }
  if (part == "loft") {
    loft(design);
  } else if (part == "blend") {
    blend(design);
  } else {
    std::fprintf(stderr, "usage: lug_bridges loft|blend <design>\n");
    return 2;
  }
  return failures == 0 ? 0 : 1;
}
