// SPDX-License-Identifier: MIT
// Boundary Surface's Fill a Loop over the edges of several surface bodies,
// each with its own continuity (mitcad#4146, GitHub mitcad/Mitcad#1393), on
// the reporter's design (never committed; found by
// tests/boundary-bodies-reported-test.cmake), through the model and the
// real kernel. In the design, BoundarySurface3 (F94) fills an opening of
// Body36 (F64.b0) after Stitch9 (F90) and Stitch10 (F92) sewed the surfaces
// round it into that one body. Here:
//   - the design as it is: BoundarySurface3's face, whose edges are the
//     rim of the hole;
//   - the marker set before Stitch9: the surfaces are separate bodies
//     (Body35 F56.b0, Body36 F64.b0, Body37 F64.b1, the two swept surfaces
//     F81.b0 and F85.b0, Body1 F2.b0); of each, the free edges that run
//     along the rim make one chain, a boundary entry of its own (whole
//     edges, some running on past the hole along a neighbour, which the
//     fill cuts where the other chains end on them);
//   - a new boundary surface over those chains, G1 to the two swept
//     surfaces and G0 to the rest: one valid face, its edges on the rim,
//     tangent to the swept surfaces along their edges;
//   - the design written and read again (the definition keeps each entry's
//     continuity): the face built again, of the same area.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <memory>
#include <fstream>
#include <iterator>
#include <optional>
#include <regex>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Surface.hxx>
#include <GProp_GProps.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad/geometry/surfaces.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

namespace fs = std::filesystem;
namespace g = mitcad::geometry;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_boundary_bodies_reported.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kOnRim = 0.01; // mm: an edge's points this close to the rim lie on it
constexpr double kPi = 3.14159265358979323846;

// The number of features before Stitch9 (F90) in the design's order.
constexpr int kBeforeStitches = 29;

// The bodies round the hole before the stitches; the swept ones are met G1.
const std::vector<std::string> kBodies = {"F2.b0", "F56.b0", "F64.b0", "F64.b1", "F81.b0", "F85.b0"};
const std::vector<std::string> kTangent = {"F81.b0", "F85.b0"};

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

std::string json_point(const gp_Pnt& p) {
  std::ostringstream out;
  out.precision(17);
  out << "[" << p.X() << ", " << p.Y() << ", " << p.Z() << "]";
  return out.str();
}

// The first feature id an answer names ("F96"), not a body's.
std::string first_feature(const std::string& answer) {
  static const std::regex feature(R"re("uid":"(F[0-9]+)")re");
  std::smatch found;
  return std::regex_search(answer, found, feature) ? found[1].str() : std::string();
}

double distance(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepExtrema_DistShapeShape d(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return d.IsDone() && d.NbSolution() > 0 ? d.Value() : 1.0e9;
}

double area(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

// `count + 1` points along an edge, its ends included.
std::vector<gp_Pnt> along(const TopoDS_Edge& edge, int count) {
  const BRepAdaptor_Curve curve(edge);
  std::vector<gp_Pnt> points;
  for (int i = 0; i <= count; ++i) {
    points.push_back(curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / count));
  }
  return points;
}

// The edges of a face as one compound.
TopoDS_Compound edges_of(const TopoDS_Face& face) {
  TopoDS_Compound rim;
  BRep_Builder builder;
  builder.MakeCompound(rim);
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    builder.Add(rim, it.Current());
  }
  return rim;
}

// Whether the edge runs along the rim for a stretch (two of its inner
// points on it, not only an end that touches it). Unstitched, the surfaces
// round the hole lie edge on edge: three of the hole's sides are parts of
// longer free edges that run on along a neighbour (F64.b1's at y = -4,
// F56.b0's at y = 4, F2.b0's two at x = 40), which the fill cuts where the
// other chains end on them.
bool on_rim(const TopoDS_Edge& edge, const TopoDS_Shape& rim) {
  const std::vector<gp_Pnt> points = along(edge, 64);
  const auto inner = std::count_if(points.begin() + 1, points.end() - 1,
                                   [&](const gp_Pnt& p) { return distance(rim, p) <= kOnRim; });
  return inner >= 2;
}

// One body's chain along the rim: its free edges on the rim, as openings
// entries (each opening by the faces it bounds and its index among those,
// each edge by its middle point).
struct Chain {
  std::string body;
  std::string openings; // the JSON array
  std::vector<TopoDS_Edge> edges;
};

// For a failed check: each free edge of the body that comes within 1 mm of
// the rim, with its nearest and farthest points' distances from it, and
// every named edge that does too.
void print_near_rim(const g::Shape& body, const std::string& uid, const TopoDS_Shape& rim) {
  const std::vector<g::OpenBoundaryEdges> openings = g::open_boundary_edges(body);
  std::vector<int> free;
  for (std::size_t k = 0; k < openings.size(); ++k) {
    for (const int e : openings[k].edges) {
      free.push_back(e);
    }
  }
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::vector<gp_Pnt> points = along(body.edge(e), 8);
    double nearest = 1.0e9;
    double farthest = 0.0;
    for (const gp_Pnt& p : points) {
      const double d = distance(rim, p);
      nearest = std::min(nearest, d);
      farthest = std::max(farthest, d);
    }
    if (nearest > 1.0) {
      continue;
    }
    const bool open = std::find(free.begin(), free.end(), e) != free.end();
    std::fprintf(stderr, "  %s edge %d (%s, %s): from (%.4f, %.4f, %.4f) to (%.4f, %.4f, %.4f), %.4g to %.4g mm from the rim\n",
                 uid.c_str(), e, open ? "free" : "named", body.edge_name(e).c_str(), points.front().X(),
                 points.front().Y(), points.front().Z(), points.back().X(), points.back().Y(), points.back().Z(),
                 nearest, farthest);
  }
}

std::optional<Chain> chain_on_rim(const g::Shape& body, const std::string& uid, const TopoDS_Shape& rim) {
  const std::vector<g::OpenBoundaryEdges> openings = g::open_boundary_edges(body);
  Chain chain{uid, "[", {}};
  bool any = false;
  for (std::size_t k = 0; k < openings.size(); ++k) {
    std::string at;
    for (const int e : openings[k].edges) {
      const TopoDS_Edge& edge = body.edge(e);
      if (!on_rim(edge, rim)) {
        continue;
      }
      const std::vector<gp_Pnt> points = along(edge, 2);
      at += (at.empty() ? "" : ", ") + json_point(points[1]);
      chain.edges.push_back(edge);
    }
    if (at.empty()) {
      continue;
    }
    // Its index among the openings that bound the same faces.
    int index = 0;
    for (std::size_t j = 0; j < k; ++j) {
      index += openings[j].faces == openings[k].faces ? 1 : 0;
    }
    std::string faces;
    for (const std::string& face : openings[k].faces) {
      faces += (faces.empty() ? "" : ", ") + json_string(face);
    }
    chain.openings += std::string(any ? ", " : "") + R"({"opening": {"faces": [)" + faces +
                      "], \"index\": " + std::to_string(index) + "}, \"at\": [" + at + "]}";
    any = true;
  }
  chain.openings += "]";
  if (!any) {
    return std::nullopt;
  }
  return chain;
}

// The worst angle (radians) between the new face's normal and the swept
// surface's along the chain's edges (either way round), at points of each.
// The two tangent chains are arcs that meet at a corner of the rim (the
// joint), tangent to each other there, and bend opposite ways from it. The
// plate of the filling is tangent to them there too, but its approximation
// by at most 9 patches turned its normal by up to 0.051 rad within the
// patch next to the joint (about 3 mm of it) and under 0.003 rad beyond,
// until port patch 4214 had the approximation made again where it turns
// the normal along a tangent boundary (mitcad#4214). Both stretches are
// held to the same limit, checked apart; the turn is printed at every
// point.
constexpr double kNearJoint = 3.5;        // mm from the joint
constexpr double kTurnNearJoint = 0.005;  // rad
constexpr double kTurnElsewhere = 0.005;  // rad

struct Turns {
  double near_joint = 0.0;
  double elsewhere = 0.0;
};

Turns worst_turn(const TopoDS_Face& face, const g::Shape& beside, const std::vector<TopoDS_Edge>& edges,
                 const std::string& body, const gp_Pnt& joint) {
  Turns worst;
  const Turns none{kPi, kPi};
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  ShapeAnalysis_Surface analysis(surface);
  for (const TopoDS_Edge& edge : edges) {
    const std::vector<gp_Pnt> points = along(edge, 12);
    for (std::size_t i = 1; i + 1 < points.size(); ++i) {
      // The face of `beside` the point lies on.
      const TopoDS_Face* on = nullptr;
      for (int f = 0; f < beside.face_count(); ++f) {
        if (distance(beside.face(f), points[i]) <= kOnRim) {
          on = &beside.face(f);
          break;
        }
      }
      if (on == nullptr) {
        return none;
      }
      const occ::handle<Geom_Surface> other = BRep_Tool::Surface(*on);
      ShapeAnalysis_Surface other_analysis(other);
      const gp_Pnt2d uv = analysis.ValueOfUV(points[i], kOnRim);
      const gp_Pnt2d other_uv = other_analysis.ValueOfUV(points[i], kOnRim);
      gp_Pnt p;
      gp_Vec du, dv, odu, odv;
      surface->D1(uv.X(), uv.Y(), p, du, dv);
      other->D1(other_uv.X(), other_uv.Y(), p, odu, odv);
      const gp_Vec n = du.Crossed(dv);
      const gp_Vec m = odu.Crossed(odv);
      if (n.Magnitude() < 1.0e-12 || m.Magnitude() < 1.0e-12) {
        return none;
      }
      const double angle = n.Angle(m);
      const double turn = std::min(angle, kPi - angle);
      const double from_joint = points[i].Distance(joint);
      std::printf("  %s at (%.3f, %.3f, %.3f), %.3f mm from the joint: the normals %.4f rad apart\n", body.c_str(),
                  points[i].X(), points[i].Y(), points[i].Z(), from_joint, turn);
      double& kept = from_joint < kNearJoint ? worst.near_joint : worst.elsewhere;
      kept = std::max(kept, turn);
    }
  }
  return worst;
}

int count_of(const std::string& text, const std::string& what) {
  int count = 0;
  for (std::size_t at = text.find(what); at != std::string::npos; at = text.find(what, at + 1)) {
    ++count;
  }
  return count;
}

void fill_unstitched(const fs::path& design) {
  rust::Box<mitcad::Document> document = mitcad::load_document(read_text(design));
  run(*document, R"({"cmd": "recompute"})");
  // The rim: the edges of BoundarySurface3's face.
  const auto original = document->body_shape("F94.b0");
  CHECK(original && original->face_count() == 1);
  if (!original || original->face_count() != 1) {
    return;
  }
  const TopoDS_Compound rim = edges_of(original->face(0));

  // Before the stitches: the surfaces round the hole are bodies of their own.
  const std::string marked = run(*document, R"({"cmd": "set_marker", "position": )" +
                                                std::to_string(kBeforeStitches) + "}");
  CHECK(marked.rfind("error: ", 0) != 0);
  std::vector<Chain> chains;
  std::vector<gp_Pnt> taken; // the middles of the edges taken, each once
  for (const std::string& uid : kBodies) {
    const auto body = document->body_shape(uid);
    CHECK(static_cast<bool>(body));
    if (!body) {
      std::fprintf(stderr, "  no body %s before the stitches\n", uid.c_str());
      continue;
    }
    auto chain = chain_on_rim(*body, uid, rim);
    if (!chain) {
      continue;
    }
    // A body whose edges along the rim another body's already give is no
    // chain of its own.
    const gp_Pnt middle = along(chain->edges.front(), 2)[1];
    if (std::any_of(taken.begin(), taken.end(), [&](const gp_Pnt& p) { return p.Distance(middle) <= kOnRim; })) {
      continue;
    }
    for (const TopoDS_Edge& edge : chain->edges) {
      taken.push_back(along(edge, 2)[1]);
    }
    chains.push_back(std::move(*chain));
  }
  std::printf("boundary bodies: %zu chains of separate bodies along the rim:", chains.size());
  for (const Chain& chain : chains) {
    std::printf(" %s (%zu edges)", chain.body.c_str(), chain.edges.size());
  }
  std::printf("\n");
  CHECK(chains.size() == 5);
  if (chains.size() != 5) {
    // What lies along the rim: its edges, and each body's edges near it.
    for (TopExp_Explorer it(rim, TopAbs_EDGE); it.More(); it.Next()) {
      const std::vector<gp_Pnt> points = along(TopoDS::Edge(it.Current()), 1);
      std::fprintf(stderr, "  rim edge from (%.4f, %.4f, %.4f) to (%.4f, %.4f, %.4f)\n", points[0].X(),
                   points[0].Y(), points[0].Z(), points[1].X(), points[1].Y(), points[1].Z());
    }
    std::vector<std::string> candidates = kBodies;
    for (const char* more : {"F51.b0", "F51.b1", "F51.b2", "F53.b0", "F54.b0"}) {
      candidates.emplace_back(more);
    }
    for (const std::string& uid : candidates) {
      if (const auto body = document->body_shape(uid)) {
        print_near_rim(*body, uid, rim);
      }
    }
  }
  bool tangent_found[2] = {false, false};
  std::string boundary;
  for (const Chain& chain : chains) {
    const auto tangent = std::find(kTangent.begin(), kTangent.end(), chain.body);
    if (tangent != kTangent.end()) {
      tangent_found[static_cast<std::size_t>(tangent - kTangent.begin())] = true;
    }
    boundary += std::string(boundary.empty() ? "" : ", ") + R"({"body": )" + json_string(chain.body) +
                R"(, "openings": )" + chain.openings +
                (tangent != kTangent.end() ? R"(, "continuity": "g1")" : "") + "}";
  }
  CHECK(tangent_found[0] && tangent_found[1]);

  const std::string answer =
      run(*document, R"({"cmd": "add_feature", "def": {"type": "boundary_surface", "boundary": [)" + boundary + "]}}");
  const std::string feature = first_feature(answer);
  CHECK(!feature.empty());
  // No feature: a body no feature has, so none.
  const auto filled = document->body_shape((feature.empty() ? std::string("F0") : feature) + ".b0");
  CHECK(static_cast<bool>(filled));
  if (!filled) {
    std::fprintf(stderr, "  answer: %s\n", answer.substr(0, 600).c_str());
    std::fprintf(stderr, "  timeline: %s\n",
                 std::string(document->query(R"({"query": "timeline"})")).substr(0, 1200).c_str());
    return;
  }
  CHECK(filled->face_count() == 1);
  CHECK(BRepCheck_Analyzer(filled->occt()).IsValid());
  if (filled->face_count() != 1) {
    return;
  }
  const TopoDS_Face face = filled->face(0);
  // Its edges run along the rim, all of it.
  for (TopExp_Explorer it(rim, TopAbs_EDGE); it.More(); it.Next()) {
    for (const gp_Pnt& p : along(TopoDS::Edge(it.Current()), 8)) {
      CHECK(distance(face, p) <= 2.0 * kOnRim);
    }
  }
  // Tangent to the swept surfaces along their edges, near the joint where
  // the two meet (an end of both chains) as closely as away from it.
  std::vector<std::vector<gp_Pnt>> tangent_ends;
  for (const Chain& chain : chains) {
    if (std::find(kTangent.begin(), kTangent.end(), chain.body) != kTangent.end()) {
      tangent_ends.emplace_back();
      for (const TopoDS_Edge& edge : chain.edges) {
        for (const gp_Pnt& p : along(edge, 1)) {
          tangent_ends.back().push_back(p);
        }
      }
    }
  }
  bool joint_found = false;
  gp_Pnt joint;
  if (tangent_ends.size() == 2) {
    for (const gp_Pnt& a : tangent_ends[0]) {
      for (const gp_Pnt& b : tangent_ends[1]) {
        if (a.Distance(b) <= kOnRim) {
          joint = a;
          joint_found = true;
        }
      }
    }
  }
  CHECK(joint_found);
  for (const Chain& chain : chains) {
    if (std::find(kTangent.begin(), kTangent.end(), chain.body) == kTangent.end()) {
      continue;
    }
    const auto beside = document->body_shape(chain.body);
    if (!beside) {
      continue;
    }
    const Turns turn = worst_turn(face, *beside, chain.edges, chain.body, joint);
    std::printf("boundary bodies: along %s the normals at most %.3g rad apart within %.3g mm of the joint, %.3g "
                "beyond\n",
                chain.body.c_str(), turn.near_joint, kNearJoint, turn.elsewhere);
    CHECK(turn.near_joint < kTurnNearJoint);
    CHECK(turn.elsewhere < kTurnElsewhere);
  }
  const double filled_area = area(face);

  // Written and read again: each entry keeps its continuity, the face is
  // built again the same.
  const std::string text(document->to_json());
  // The file is written with a space after each colon.
  CHECK(count_of(text, "\"continuity\":\"g1\"") + count_of(text, "\"continuity\": \"g1\"") >= 2);
  rust::Box<mitcad::Document> reopened = mitcad::load_document(text);
  run(*reopened, R"({"cmd": "recompute"})");
  const auto again = reopened->body_shape(feature + ".b0");
  CHECK(again && again->face_count() == 1);
  if (again && again->face_count() == 1) {
    CHECK(BRepCheck_Analyzer(again->occt()).IsValid());
    CHECK(std::abs(area(again->face(0)) - filled_area) <= 1.0e-6 * filled_area);
  }
  std::printf("boundary bodies: a face of %.6g mm2 over %zu bodies' edges\n", filled_area, chains.size());
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(boundary_bodies_reported) {
  const fs::path design = argc > 1 ? fs::path(argv[1]) : fs::path();
  if (design.empty() || !fs::is_regular_file(design)) {
    std::fprintf(stderr, "usage: boundary_bodies_reported <design>\n");
    return 2;
  }
  fill_unstitched(design);
  return failures == 0 ? 0 : 1;
}
