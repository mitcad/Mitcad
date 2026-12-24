// SPDX-License-Identifier: MIT
// A ring joined with a collar and a coaxial pin a little wider than its eye
// overlap (mitcad#6097, found while checking an eye bolt). The collar, a
// plain cylinder from the ring's lowest point, does not reach the pin, so
// the pin shares with the joined body what it shares with the ring alone.
//
// The join made the ring's torus face anew: a torus' seam where its tube
// closes (the ring's outer equator, cut open by the collar) was taken for a
// seam left by faces joined, and the healing that puts one seam in gave the
// face seams opposite the collar's opening, on the inner equator, right at
// the eye. The body is valid and has its volume, but the kernel's booleans
// of it with a pin of +0.02 to +0.3 mm came out empty without an error:
// the interference check said the two do not overlap, a cut removed nothing.
//
// The reported table (a torus 35/10 with a collar 25 x 8) and the second
// ring (28/8 with a collar 20 x 6): the joined body's torus face has its
// seams where the surface closes, and the interference check, Intersect and
// Cut give the ring's own overlap. The last test makes the face as the
// healing made it, as a body healed by an import or saved by an earlier
// version has it (mitcad#6103, port patch 6103): the check, Intersect, Cut
// and Join give the ring's own overlap there too.
//
// A band of a torus between two rims (a disc's rounded rim) has one seam
// only, round the tube, and the healing puts it at a vertex of the rims, not
// where the surface closes. A piece of the rim cut out and put back leaves
// one seam at one place round the axis, not the slanted line the pieces were
// joined at, and the next piece cut out beside it goes back as well
// (mitcad#5992: a design's second rounding beside such a rim was refused).
//
// The disc's side, a cylinder, goes through the same: the second piece cut
// out holds the line where the side's surface closes, the seam lies at the
// first cut, and the join of what is left moves its curves by a whole turn
// on the surface the piece shares with it. The piece put back had one edge a
// turn away from its others, and the join was refused ("the outline of a
// face of the result does not close up"); it is made with the piece on
// surfaces of its own. Both orders of the two cuts: with the piece over the
// closing line first, the rim's new seam lies beside the second cut.

#include <cmath>
#include <cstdio>
#include <optional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom2d_Curve.hxx>
#include <NCollection_HSequence.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_FreeBounds.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeFix_Face.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/analysis/interference.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"

namespace {

namespace g = mitcad::geometry;

struct Ring {
  double radius;           // of the ring's middle circle
  double tube;             // the section's radius
  double collar;           // the collar's radius
  double height;           // and height
  std::vector<double> over; // the pin's diameter over the eye's

  double eye() const { return radius - tube; }
  double middle() const { return radius + tube; } // the axis' height
};

const std::vector<Ring>& rings() {
  static const std::vector<Ring> all = {{17.5, 5.0, 12.5, 8.0, {0.02, 0.1, 0.2, 0.3, 0.5}},
                                        {14.0, 4.0, 10.0, 6.0, {0.02, 0.1, 0.2, 0.3}}};
  return all;
}

// The model's xz plane at `y` along its normal: x along x, y along -z.
g::Frame upright(double y, double z) {
  g::Frame frame;
  frame.origin = gp_Pnt(0.0, y, z);
  frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  frame.y_axis = gp_Dir(0.0, 0.0, -1.0);
  return frame;
}

g::ShapePtr torus(const Ring& ring) {
  return g::primitive({"F1", upright(0.0, ring.middle()), g::PrimitiveKind::Torus, ring.radius, ring.tube, 0.0});
}

// A symmetric cylinder 50 long about the ring's axis.
g::ShapePtr pin(const Ring& ring, double radius) {
  return g::primitive({"F3", upright(-25.0, ring.middle()), g::PrimitiveKind::Cylinder, radius, 0.0, 50.0});
}

// The ring joined with its collar, as the Cylinder feature joins it.
g::ShapePtr with_collar(const Ring& ring) {
  const g::ShapePtr alone = torus(ring);
  const g::ShapePtr collar =
      g::primitive({"F2", g::Frame(), g::PrimitiveKind::Cylinder, ring.collar, 0.0, ring.height});
  const g::BooleanResult joined = g::boolean(g::BooleanOp::Join, {alone.get()}, *collar);
  CHECK(joined.pieces.size() == 1);
  return joined.pieces.size() == 1 ? joined.pieces.front().shape : nullptr;
}

// What a pin of radius `radius` shares with the ring: cylindrical shells of
// the tube, r = ring.radius - tube cos(t).
double shared(const Ring& ring, double radius) {
  constexpr int kSteps = 20000;
  const double end = std::acos((ring.radius - radius) / ring.tube);
  double sum = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    const double t = end * (i + 0.5) / kSteps;
    const double s = ring.tube * std::sin(t);
    sum += (ring.radius - ring.tube * std::cos(t)) * 2.0 * s * s;
  }
  return 2.0 * test::kPi * sum * end / kSteps;
}

std::optional<TopoDS_Face> torus_face(const TopoDS_Shape& body) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current()), false).GetType() == GeomAbs_Torus) {
      return TopoDS::Face(it.Current());
    }
  }
  return std::nullopt;
}

// How many edges of a torus face are seams, and how many of those lie
// elsewhere than where the surface closes (u or v a whole turn).
struct Seams {
  int all = 0;
  int off = 0;
};
Seams seams_of(const TopoDS_Face& face) {
  const double turn = 2.0 * test::kPi;
  const auto closes = [turn](double at) { return std::abs(at - turn * std::round(at / turn)) < 1.0e-9; };
  Seams seams;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (!BRep_Tool::IsClosed(edge, face)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    const gp_Pnt2d a = curve->Value(first + 0.3 * (last - first));
    const gp_Pnt2d b = curve->Value(first + 0.6 * (last - first));
    ++seams.all;
    const bool round_the_tube = std::abs(a.X() - b.X()) < 1.0e-9;
    seams.off += (round_the_tube ? closes(a.X()) : closes(a.Y())) ? 0 : 1;
  }
  return seams;
}

double interference(const g::Shape& a, const g::Shape& b) {
  const auto found = mitcad::analysis::interferences({a.occt(), b.occt()});
  CHECK(found.size() <= 1);
  return found.empty() ? 0.0 : found.front().volume;
}

void test_a_joined_ring_keeps_its_seams() {
  for (const Ring& ring : rings()) {
    const g::ShapePtr body = with_collar(ring);
    const std::optional<TopoDS_Face> face = body ? torus_face(body->occt()) : std::nullopt;
    CHECK(face.has_value());
    if (!face) {
      continue;
    }
    const Seams seams = seams_of(*face);
    std::printf("  ring %g: %d seam uses, %d off the surface's seams\n", ring.radius, seams.all, seams.off);
    CHECK(seams.all > 0);
    CHECK(seams.off == 0);
    CHECK(body->face_count() == 5);
  }
}

void test_a_pin_wider_than_the_eye_overlaps_the_joined_ring() {
  for (const Ring& ring : rings()) {
    const g::ShapePtr alone = torus(ring);
    const g::ShapePtr body = with_collar(ring);
    if (!body) {
      continue;
    }
    const double volume = g::volume(*body);
    for (const double over : ring.over) {
      const double expected = shared(ring, ring.eye() + over / 2.0);
      const g::ShapePtr wide = pin(ring, ring.eye() + over / 2.0);
      const double by_check = interference(*body, *wide);
      const double by_check_alone = interference(*alone, *wide);
      const g::BooleanResult common = g::boolean(g::BooleanOp::Intersect, {body.get()}, *wide);
      const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {body.get()}, *wide);
      CHECK(common.pieces.size() == 1);
      CHECK(cut.pieces.size() == 1);
      const double kept = common.pieces.size() == 1 ? g::volume(*common.pieces.front().shape) : 0.0;
      const double removed = cut.pieces.size() == 1 ? volume - g::volume(*cut.pieces.front().shape) : 0.0;
      std::printf("  eye %g, pin +%g: %.6f mm3; check %.6f (ring alone %.6f), intersect %.6f, cut %.6f\n",
                  2.0 * ring.eye(), over, expected, by_check, by_check_alone, kept, removed);
      CHECK(std::abs(by_check - expected) <= 1.0e-4 * expected);
      CHECK(std::abs(by_check_alone - expected) <= 1.0e-4 * expected);
      CHECK(std::abs(kept - expected) <= 1.0e-4 * expected);
      // (A difference of volumes of 10^4 mm3.)
      CHECK(std::abs(removed - expected) <= 1.0e-3 * expected + 1.0e-4);
    }
    // A pin with play in the eye shares nothing.
    CHECK(interference(*body, *pin(ring, ring.eye() - 0.05)) == 0.0);
  }
}

// The joined ring with its torus face as the healing makes it from the
// face's outline without its seams (ShapeFix_Face, the face its context
// holds): seams opposite the opening. None where it comes out otherwise.
std::optional<TopoDS_Shape> ring_with_seams_at_the_eye(const g::Shape& body) {
  const std::optional<TopoDS_Face> found = torus_face(body.occt());
  if (!found) {
    return std::nullopt;
  }
  const TopoDS_Face forward = TopoDS::Face(found->Oriented(TopAbs_FORWARD));
  const occ::handle<NCollection_HSequence<TopoDS_Shape>> edges = new NCollection_HSequence<TopoDS_Shape>();
  for (TopExp_Explorer it(forward, TopAbs_EDGE); it.More(); it.Next()) {
    if (!BRep_Tool::IsClosed(TopoDS::Edge(it.Current()), forward)) {
      edges->Append(it.Current());
    }
  }
  const occ::handle<NCollection_HSequence<TopoDS_Shape>> wires =
      ShapeAnalysis_FreeBounds::ConnectEdgesToWires(edges, Precision::Confusion(), true);
  TopLoc_Location location;
  BRep_Builder builder;
  TopoDS_Face bare;
  builder.MakeFace(bare, BRep_Tool::Surface(forward, location), location, BRep_Tool::Tolerance(forward));
  for (const TopoDS_Shape& wire : *wires) {
    builder.Add(bare, wire);
  }
  ShapeFix_Face fix(bare);
  fix.SetContext(new ShapeBuild_ReShape());
  fix.Perform();
  const TopoDS_Shape healed = fix.Result();
  if (healed.IsNull() || healed.ShapeType() != TopAbs_FACE || seams_of(TopoDS::Face(healed)).off == 0) {
    return std::nullopt;
  }
  const occ::handle<ShapeBuild_ReShape> reshape = new ShapeBuild_ReShape();
  reshape->Replace(forward, healed);
  const TopoDS_Shape result = reshape->Apply(body.occt());
  return BRepCheck_Analyzer(result).IsValid() ? std::optional<TopoDS_Shape>(result) : std::nullopt;
}

void test_a_pin_overlaps_a_ring_with_its_seams_at_the_eye() {
  for (const Ring& ring : rings()) {
    const g::ShapePtr joined = with_collar(ring);
    const std::optional<TopoDS_Shape> odd = joined ? ring_with_seams_at_the_eye(*joined) : std::nullopt;
    CHECK(odd.has_value());
    if (!odd) {
      continue;
    }
    const g::Shape body(*odd);
    const double volume = g::volume(body);
    CHECK_NEAR(volume, g::volume(*joined));
    for (const double over : ring.over) {
      const double expected = shared(ring, ring.eye() + over / 2.0);
      const g::ShapePtr wide = pin(ring, ring.eye() + over / 2.0);
      const double by_check = interference(body, *wide);
      const g::BooleanResult common = g::boolean(g::BooleanOp::Intersect, {&body}, *wide);
      const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {&body}, *wide);
      const g::BooleanResult join = g::boolean(g::BooleanOp::Join, {&body}, *wide);
      CHECK(common.pieces.size() == 1);
      CHECK(cut.pieces.size() == 1);
      CHECK(join.pieces.size() == 1);
      const double kept = common.pieces.size() == 1 ? g::volume(*common.pieces.front().shape) : 0.0;
      const double removed = cut.pieces.size() == 1 ? volume - g::volume(*cut.pieces.front().shape) : 0.0;
      const double once =
          join.pieces.size() == 1 ? volume + g::volume(*wide) - g::volume(*join.pieces.front().shape) : 0.0;
      std::printf("  eye %g, pin +%g, seams at the eye: %.6f mm3; check %.6f, intersect %.6f, cut %.6f, join %.6f\n",
                  2.0 * ring.eye(), over, expected, by_check, kept, removed, once);
      CHECK(std::abs(by_check - expected) <= 1.0e-4 * expected);
      CHECK(std::abs(kept - expected) <= 1.0e-4 * expected);
      // (Differences of volumes of 10^4 mm3, of a face with a seam 1e-5 mm
      // off its torus.)
      CHECK(std::abs(removed - expected) <= 1.0e-3 * expected + 1.0e-3);
      CHECK(std::abs(once - expected) <= 1.0e-3 * expected + 1.0e-3);
    }
    // Nothing is made up for a pin with play.
    CHECK(interference(body, *pin(ring, ring.eye() - 0.05)) == 0.0);
  }
}

// A disc of radius 30, 10 high, its top rim rounded with 3: the rounding a
// quarter of a torus' tube.
g::ShapePtr rounded_disc() {
  const g::ShapePtr disc = g::primitive({"F1", g::Frame(), g::PrimitiveKind::Cylinder, 30.0, 0.0, 10.0});
  for (int e = 0; e < disc->edge_count(); ++e) {
    const BRepAdaptor_Curve curve(disc->edge(e));
    if (curve.GetType() == GeomAbs_Circle && curve.Value(curve.FirstParameter()).Z() > 5.0) {
      return g::fillet("F2", *disc, std::vector<std::string>{disc->edge_name(e)}, 3.0);
    }
  }
  return nullptr;
}

// Whether every seam of the torus band `face` runs round the tube at one and
// the same place round the axis, and there is one.
bool one_seam_round_the_tube(const TopoDS_Face& face) {
  const double turn = 2.0 * test::kPi;
  std::optional<double> place;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (!BRep_Tool::IsClosed(edge, face)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    const double from = curve->Value(first).X();
    const double to = curve->Value(last).X();
    const double off = place ? from - *place : 0.0;
    if (std::abs(from - to) > 1.0e-9 || std::abs(off - turn * std::round(off / turn)) > 1.0e-9) {
      return false;
    }
    place = place.value_or(from);
  }
  return place.has_value();
}

// Boxes across the rim, their sides slanted to the tube's sections.
struct RimBox {
  double y;
  double width;
};

void rim_cut_and_put_back(const std::vector<RimBox>& boxes) {
  const g::ShapePtr disc = rounded_disc();
  CHECK(disc != nullptr);
  if (!disc) {
    return;
  }
  const double volume = g::volume(*disc);
  const int faces = disc->face_count();
  g::ShapePtr body = disc;
  for (const RimBox& box : boxes) {
    // (Told at once: a boolean that throws ends the test here.)
    std::printf("  rim cut at y %g\n", box.y);
    std::fflush(stdout);
    g::Frame corner;
    corner.origin = gp_Pnt(25.0, box.y, -1.0);
    const g::ShapePtr region = g::primitive({"F3", corner, g::PrimitiveKind::Box, 15.0, box.width, 12.0});
    const g::BooleanResult cleared = g::boolean(g::BooleanOp::Cut, {body.get()}, *region);
    const g::BooleanResult taken = g::boolean(g::BooleanOp::Intersect, {body.get()}, *region);
    CHECK(cleared.pieces.size() == 1);
    CHECK(taken.pieces.size() == 1);
    if (cleared.pieces.size() != 1 || taken.pieces.size() != 1) {
      return;
    }
    const g::BooleanResult joined =
        g::boolean(g::BooleanOp::Join, {cleared.pieces.front().shape.get()}, *taken.pieces.front().shape);
    CHECK(joined.pieces.size() == 1);
    if (joined.pieces.size() != 1) {
      return;
    }
    body = joined.pieces.front().shape;
    const std::optional<TopoDS_Face> rim = torus_face(body->occt());
    std::printf("  rim cut at y %g and put back: %d faces (%d), %.9f mm3 (%.9f)\n", box.y, body->face_count(), faces,
                g::volume(*body), volume);
    CHECK(rim.has_value() && one_seam_round_the_tube(*rim));
    CHECK(body->face_count() == faces);
    CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
    CHECK(std::abs(g::volume(*body) - volume) <= 1.0e-7 * volume);
  }
}

void test_a_rounded_rim_cut_and_put_back_twice() {
  // One away from where the disc's round surfaces close (at +x), one over it.
  const RimBox beside{-20.0, 8.0};
  const RimBox over{-6.0, 12.0};
  rim_cut_and_put_back({beside, over});
  rim_cut_and_put_back({over, beside});
}

} // namespace

MITCAD_BUNDLED_TEST(join_ring_collar) {
  test_a_joined_ring_keeps_its_seams();
  test_a_pin_wider_than_the_eye_overlaps_the_joined_ring();
  test_a_pin_overlaps_a_ring_with_its_seams_at_the_eye();
  test_a_rounded_rim_cut_and_put_back_twice();
  return test::failures == 0 ? 0 : 1;
}
