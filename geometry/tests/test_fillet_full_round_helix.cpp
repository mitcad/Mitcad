// SPDX-License-Identifier: MIT
// Fillet's Full Round along a helix (mitcad#8050): a bar of 4 x 10 mm swept
// round an axis, its crest at 20 mm from it, between two flanks whose lines
// run through the axis. Both edges of the crest rounded with the radius that
// takes it away: the two roundings only touch, along the crest's middle.
//
// The exact shape: the ball that touches both flanks and the crest runs along
// a helix of the bar's pitch at 20 - R from the axis. A flank is the screw of
// a line across the axis; its point nearest to the ball's centre gives R by
// one equation (ball()), 1.98807 mm here, a little less than half the crest.
// Every point of the rounding lies R from that helix, and as the bar ends on
// planes through the axis, the volume is its section's, swept round.
//
// Three bodies: the bar three quarters of a turn and six turns long, and the
// reported thread, six turns joined to a round core whose edges with the
// flanks are rounded with 3 mm first: a strip 0.014 mm wide is left of each
// flank between those roundings and the crest's.
//
// The fillet is one valid closed solid without a note or an information (a
// smaller size built instead says so in one), the crest is gone, its name is
// on the rounding, and a constant fillet with the same radius is the same
// body.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "../src/dressup_words.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kInner = 10.0;
constexpr double kCrest = 20.0;
constexpr double kWide = 4.0;
constexpr double kCore = 15.0;
constexpr double kRoot = 3.0;
constexpr double kPitch = 74.5 / 6.0;
constexpr double kTurns = 6.0;
constexpr double kRise = kPitch / (2.0 * kPi); // along the axis, a radian
constexpr double kOffHelix = 2.0e-3;           // mm: the walk's and the sweep's approximations

// The bar, its profile in the plane y = 0 between z = -kWide and 0.
ShapePtr bar(double turns) {
  PathCurve piece;
  piece.name = "c1";
  piece.curve.kind = ModelCurveKind::Helix;
  piece.curve.center = gp_Pnt(0, 0, 0);
  piece.curve.normal = gp_Dir(0, 0, 1);
  piece.curve.x_axis = gp_Dir(1, 0, 0);
  piece.curve.major = kCrest;
  piece.curve.minor = kPitch;
  piece.curve.first = 0;
  piece.curve.last = 2.0 * kPi * turns;
  SweepSpec spec;
  spec.feature = "F3";
  spec.frame.x_axis = gp_Dir(1, 0, 0);
  spec.frame.y_axis = gp_Dir(0, 0, -1);
  spec.regions = {rectangle(1, kInner, 0, kCrest - kInner, kWide)};
  spec.path = {piece};
  return sweep(spec);
}

// The reported thread: the bar round a core of radius 15, its roots rounded.
ShapePtr thread(double turns) {
  const ShapePtr ridge = bar(turns);
  const ShapePtr core = extrude("F5", {circle(5, 0, 0, kCore)}, -10.0, kPitch * turns + 6.0);
  const BooleanResult joined = boolean(BooleanOp::Join, {ridge.get()}, *core);
  CHECK(joined.pieces.size() == 1);
  const Shape& body = *joined.pieces.front().shape;
  std::vector<std::string> roots;
  for (const int flank : {0, 2}) {
    for (int e = 0; e < body.edge_count(); ++e) {
      const std::string& name = body.edge_name(e);
      if (name.find(side("F3", 1, flank)) != std::string::npos && name.find("F5:side(") != std::string::npos) {
        roots.push_back(name);
      }
    }
  }
  CHECK(roots.size() >= 2);
  return fillet("F6", body, roots, kRoot);
}

// How far the ball's centre, `at` from the axis midway between the flanks,
// lies from a flank: the flank's point turned by t from it is nearest at
// at cos(t) from the axis.
double to_flank(double at) {
  double best = 1.0e9;
  for (int i = -20000; i <= 20000; ++i) {
    const double t = 1.0e-5 * i;
    const double along = kRise * t + kWide / 2.0;
    best = std::min(best, std::hypot(along, at * std::sin(t)));
  }
  return best;
}

// The radius of the ball that touches the crest and both flanks.
double ball() {
  double low = 1.0;
  double high = kWide / 2.0;
  for (int i = 0; i < 40; ++i) {
    const double r = (low + high) / 2.0;
    (to_flank(kCrest - r) > r ? low : high) = r;
  }
  return (low + high) / 2.0;
}

// How far a point lies from the helix of the ball's centre.
double to_helix(const gp_Pnt& p, double at) {
  const double out = std::hypot(p.X(), p.Y());
  const double turned = std::atan2(p.Y(), p.X());
  const double raised = p.Z() + kWide / 2.0;
  const double whole = std::round((raised / kRise - turned) / (2.0 * kPi));
  double t = turned + 2.0 * kPi * whole;
  for (int i = 0; i < 30; ++i) {
    const double slope = out * at * std::sin(t - turned) - kRise * (raised - kRise * t);
    const double bend = out * at * std::cos(t - turned) + kRise * kRise;
    t -= slope / bend;
  }
  const double along = raised - kRise * t;
  return std::sqrt(out * out + at * at - 2.0 * out * at * std::cos(t - turned) + along * along);
}

// What the roundings take from the bar: at each distance from the axis the
// rounding's half width in a plane through it, from the ball's circles that
// pass there.
double taken(double r, double turns) {
  const double at = kCrest - r;
  constexpr int kSteps = 4000;
  double sum = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    // (Finer towards the crest, where the half width falls steeply.)
    const double s = (i + 0.5) / kSteps;
    const double out = at + r * (1.0 - s * s);
    double half = 0.0;
    for (int k = -400; k <= 400; ++k) {
      const double t = 1.0e-3 * k;
      const double left = r * r - out * out - at * at + 2.0 * out * at * std::cos(t);
      if (left >= 0.0) {
        half = std::max(half, kRise * t + std::sqrt(left));
      }
    }
    sum += (kWide - 2.0 * std::min(half, kWide / 2.0)) * out * 2.0 * r * s / kSteps;
  }
  return sum * 2.0 * kPi * turns;
}

bool holds(const std::string& name, const std::string& part) { return name.find(part) != std::string::npos; }

// The crest's edge along each flank, one of its pieces: the tangent chain
// takes the others.
std::vector<std::string> crest_edges(const Shape& body) {
  std::vector<std::string> found;
  for (const int flank : {0, 2}) {
    for (int e = 0; e < body.edge_count(); ++e) {
      const std::string& name = body.edge_name(e);
      if (holds(name, side("F3", 1, 1)) && holds(name, side("F3", 1, flank))) {
        found.push_back(name);
        break;
      }
    }
  }
  return found;
}

std::string told(const Shape& shape) {
  std::string text;
  for (const std::string& note : shape.notes()) {
    text += " note: " + note;
  }
  for (const std::string& info : shape.infos()) {
    text += " info: " + info;
  }
  return text;
}

// What became of each full round at its exact size, printed when all have run:
// a test's end is what its report always shows, and the traces are long.
std::vector<std::string>& exact_sizes() {
  static std::vector<std::string> all;
  return all;
}

// How the kernel's build at the exact size ended, from the fillet's trace: its
// contours' states and pieces, its corners' messages and the error it gave way
// with. The builds after that are the smaller size's.
std::string at_exact_size(const std::vector<std::string>& trace) {
  constexpr std::size_t kLongest = 450;
  std::vector<std::string> kept;
  bool gave_way = false;
  for (const std::string& line : trace) {
    gave_way = holds(line, "at its exact size: ");
    if ((gave_way || holds(line, "the kernel's build") || holds(line, "the kernel's message")) &&
        std::find(kept.begin(), kept.end(), line) == kept.end()) {
      kept.push_back(line);
    }
    if (gave_way) {
      break;
    }
  }
  std::string text;
  for (const std::string& line : kept) {
    text += (text.empty() ? "" : " | ") + line;
  }
  if (text.size() > kLongest) {
    text = "..." + text.substr(text.size() - kLongest);
  }
  return (gave_way ? "gave way: " : "built: ") + text;
}

void check_rounded(const char* what, const Shape& body, const FilletSet& set, double turns, double r) {
  const detail::DressupTraceLines trace;
  const auto began = std::chrono::steady_clock::now();
  const ShapePtr made = fillet("F9", body, {set});
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - began).count();
  if (set.size == FilletSize::FullRound) {
    exact_sizes().push_back(std::to_string(body.face_count()) + " faces, " + std::to_string(turns) + " turns, " +
                            at_exact_size(trace.lines()));
  }
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  std::printf("%s: %.2f s, %d faces, volume %.6f of %.6f, %.6f taken expected%s\n", what, seconds, made->face_count(),
              volume(*made), volume(body), taken(r, turns), told(*made).c_str());
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer s(made->occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  int shells = 0;
  for (TopExp_Explorer s(made->occt(), TopAbs_SHELL); s.More(); s.Next()) {
    ++shells;
    CHECK(BRep_Tool::IsClosed(s.Current()));
  }
  CHECK(solids == 1 && shells == 1);
  CHECK(made->notes().empty() && made->infos().empty());
  CHECK_NEAR_TOL(volume(body) - volume(*made), taken(r, turns), 3.0e-3);

  const std::string crest = side("F3", 1, 1);
  double off = 0.0;
  int named = 0;
  for (int f = 0; f < made->face_count(); ++f) {
    const NameList& names = made->face_names(f);
    const bool rounding =
        std::any_of(names.begin(), names.end(), [](const std::string& n) { return n.rfind("F9:fillet(", 0) == 0; });
    const bool was_crest =
        std::any_of(names.begin(), names.end(), [&](const std::string& n) { return n.rfind(crest, 0) == 0; });
    named += was_crest ? 1 : 0;
    // (The crest itself is gone: its name is on a rounding only.)
    CHECK(rounding || !was_crest);
    if (!rounding) {
      continue;
    }
    const TopoDS_Face& face = made->face(f);
    const BRepAdaptor_Surface surface(face);
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    int inside = 0;
    for (int i = 0; i <= 24; ++i) {
      for (int j = 0; j <= 24; ++j) {
        const gp_Pnt2d at(u0 + (u1 - u0) * i / 24.0, v0 + (v1 - v0) * j / 24.0);
        if (BRepClass_FaceClassifier(face, at, 1.0e-7).State() == TopAbs_OUT) {
          continue;
        }
        ++inside;
        off = std::max(off, std::abs(to_helix(surface.Value(at.X(), at.Y()), kCrest - r) - r));
      }
    }
    CHECK(inside > 0);
  }
  std::printf("  the rounding lies within %.3g mm of the ball's way\n", off);
  CHECK(off < kOffHelix);
  CHECK(named >= 1 || set.size != FilletSize::FullRound);
}

void check_crest(const ShapePtr& body, double turns) {
  const std::vector<std::string> edges = crest_edges(*body);
  CHECK(edges.size() == 2);
  if (edges.size() != 2) {
    return;
  }
  const double r = ball();
  std::printf("%g turns, %d faces, the ball's radius %.9f\n", turns, body->face_count(), r);
  FilletSet set;
  set.edges = edges;
  set.size = FilletSize::FullRound;
  check_rounded("full round", *body, set, turns, r);
  set.size = FilletSize::Constant;
  set.radius = r;
  check_rounded("constant", *body, set, turns, r);
}

void test_part_of_a_turn() { check_crest(bar(0.75), 0.75); }
void test_six_turns() { check_crest(bar(kTurns), kTurns); }
void test_reported_thread() { check_crest(thread(kTurns), kTurns); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_full_round_helix) {
  test::guarded("the crest of three quarters of a turn", test::test_part_of_a_turn);
  test::guarded("the crest of six turns", test::test_six_turns);
  test::guarded("the crest of the reported thread", test::test_reported_thread);
  for (const std::string& line : test::exact_sizes()) {
    std::printf("exact size: %s\n", line.c_str());
  }
  std::fflush(stdout);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("fillet full round helix: all checks passed\n");
  return 0;
}
