// SPDX-License-Identifier: MIT
// Sweeps that follow a frame of their own past the center of a bend of their
// path (mitcad#7059): along guide surfaces, in the path's Frenet frame, along
// an auxiliary curve (by the plane rule and by the fraction of its length),
// with a fixed and with a constant binormal. The search for folds knew none of
// those frames, and a body that passes through itself in the bend was given
// with no error.
//
// - Round a bend of radius 20 between two legs of 30, a bar 2 high from 25
//   inside the path to 5 outside it: in every mode that keeps the bar in the
//   bend's plane one sound solid from pieces, which it says, of the volume of
//   what the legs and the turned bar cover together. From 15 inside to 5
//   outside: as before, in one piece, its volume by Pappus. The guide
//   surfaces are then flat and round faces, each leg on one of its own: the
//   legs' sides are planes.
// - Along the quarter arc alone what lies past the center touches the rest in
//   a line only, which is no solid of pieces: in one piece where the kernel's
//   check takes that as a valid solid of positive volume, with a note of the
//   reach, the radius and a place, else refused with them. So is a bar that an
//   auxiliary curve turns into the bend, one about a constant binormal that
//   leans, one in the Frenet frame of a helix (which lies in no plane), one
//   along a spline in no plane in the frame every sweep follows, and a circle
//   narrowed to a point in the Frenet frame. Bars clear of the centers build in
//   the same frames.
// - The copies looked at end where the sweep's end face lies, in each frame
//   that turns the profile.
// - Unit checks: a circle tilted along a line folds where it tilts faster than
//   it goes on; a profile through the axis of a helix, moved as a screw, folds
//   where it reaches past the axis and not where it touches it.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <functional>
#include <limits>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Quaternion.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/framed_copies.hpp"
#include "../src/spine.hpp"
#include "../src/varied_folds.hpp"
#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 20.0; // the bend's
constexpr double kLeg = 30.0;
constexpr const char* kPast =
    "the profile reaches 25\xC2\xA0mm towards the center of a bend of the path with "
    "radius 20\xC2\xA0mm";
constexpr const char* kBend = " towards the center of a bend of the path with radius ";

ModelCurve leg(const gp_Pnt& a, const gp_Pnt& b) {
  ModelCurve line;
  line.kind = ModelCurveKind::Line;
  line.start = a;
  line.end = b;
  return line;
}

// A quarter circle about the origin from the X axis to the Y axis.
ModelCurve quarter_arc(double radius) {
  ModelCurve arc;
  arc.kind = ModelCurveKind::Conic;
  arc.center = gp_Pnt(0, 0, 0);
  arc.normal = gp_Dir(0, 0, 1);
  arc.x_axis = gp_Dir(1, 0, 0);
  arc.major = arc.minor = radius;
  arc.first = 0.0;
  arc.last = kPi / 2.0;
  return arc;
}

Path quarter(double radius = kRadius) { return {{"c1", quarter_arc(radius)}}; }

// The same between two legs.
Path bent(double radius = kRadius) {
  return {{"c1", leg(gp_Pnt(radius, -kLeg, 0), gp_Pnt(radius, 0, 0))},
          {"c2", quarter_arc(radius)},
          {"c3", leg(gp_Pnt(0, radius, 0), gp_Pnt(-kLeg, radius, 0))}};
}

// A turn of a helix about the Z axis of radius 5 that climbs as steeply as it
// turns: it bends with radius (5^2 + 5^2) / 5 = 10.
Path helix() {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Helix;
  curve.center = gp_Pnt(0, 0, 0);
  curve.normal = gp_Dir(0, 0, 1);
  curve.x_axis = gp_Dir(1, 0, 0);
  curve.major = 5.0;
  curve.minor = 10.0 * kPi;
  curve.first = 0.0;
  curve.last = 2.0 * kPi;
  return {{"c1", curve}};
}

// A spline in no plane with a loop of a radius of some 6 in its middle.
Path spatial_loop() {
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = 3;
  curve.poles = {gp_Pnt(0, 0, 0), gp_Pnt(120, 100, 8), gp_Pnt(-40, 100, 16), gp_Pnt(80, 0, 24)};
  curve.knots = {0, 0, 0, 0, 1, 1, 1, 1};
  return {{"c1", curve}};
}

Region named(Region region) {
  region.name = "r1";
  int next = 1;
  for (Segment& segment : region.loops.front().segments) {
    segment.name = "c" + std::to_string(next++);
  }
  return region;
}

Region bar(double x, double y, double width, double height) { return named(rectangle_region(x, y, width, height)); }

// A sweep of the region square to the path at its start; its x axis points
// away from the bends' centers.
SweepSpec along(const Path& path, const Region& region) {
  const detail::Spine spine(detail::path_wire(path));
  const gp_Dir t = spine.tangent(0.0);
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame.origin = spine.point(0.0);
  spec.frame.x_axis = t.Crossed(gp_Dir(0, 0, 1));
  spec.frame.y_axis = t.Crossed(spec.frame.x_axis);
  spec.regions = {region};
  spec.path = path;
  spec.extent1 = 1.0;
  spec.extent2 = 1.0;
  spec.orientation = SweepOrientation::Perpendicular;
  return spec;
}

double length_of(const Path& path) { return detail::Spine(detail::path_wire(path)).length(); }

double held(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

bool one_valid_solid(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  return solids == 1 && BRepCheck_Analyzer(shape.occt()).IsValid();
}

bool says_pieces(const Shape& shape) {
  const std::vector<std::string>& infos = shape.infos();
  return std::any_of(infos.begin(), infos.end(),
                     [](const std::string& info) { return info.find("built in pieces") != std::string::npos; });
}

void check_built(const std::string& what, const SweepSpec& spec, std::optional<double> volume, bool pieces) {
  std::fprintf(stderr, "-- %s\n", what.c_str());
  try {
    const ShapePtr built = sweep(spec);
    std::printf("%s: %.6f mm3, expected %.6f, in pieces %d\n", what.c_str(), held(*built), volume.value_or(-1.0),
                int(says_pieces(*built)));
    CHECK(one_valid_solid(*built));
    CHECK(says_pieces(*built) == pieces);
    CHECK(held(*built) > 0.0);
    CHECK(built->notes().empty());
    if (volume) {
      CHECK_NEAR_TOL(held(*built), *volume, 1e-4);
    }
    CHECK(built->find_faces("F5:start(r1)").size() == 1 && built->find_faces("F5:end(r1)").size() == 1);
  } catch (const std::exception& error) {
    std::printf("%s: %s\n", what.c_str(), error.what());
    CHECK(false);
  }
}

// A sweep past the center of a bend: a sound solid in one piece with a note of
// the words, or refused with them; a point as its place either way.
void check_told(const std::string& what, const SweepSpec& spec, const std::string& words) {
  std::fprintf(stderr, "-- %s\n", what.c_str());
  ShapePtr built;
  try {
    built = sweep(spec);
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    std::printf("%s: refused: %s\n", what.c_str(), text.c_str());
    CHECK(text.find("the sweep could not be built: ") == 0);
    CHECK(text.find(words) != std::string::npos);
    CHECK(text.find("\"places\":[{\"kind\":\"point\"") != std::string::npos);
    return;
  }
  const double holds = mitcad::geometry::volume(*built);
  std::printf("%s: built, %.6f mm3\n", what.c_str(), holds);
  CHECK(one_valid_solid(*built));
  CHECK(!says_pieces(*built));
  CHECK(holds > 0.0);
  CHECK(built->notes().size() == 1 && built->note_places().size() == 1);
  if (built->notes().size() == 1 && built->note_places().size() == 1) {
    const std::string& note = built->notes().front();
    std::printf("  note: %s\n", note.c_str());
    CHECK(note.find("the sweep passes through itself: ") == 0 && note.find(words) != std::string::npos);
    CHECK(built->note_places().front().size() == 1 &&
          built->note_places().front().front().kind == Shape::NotePlace::Kind::Point);
  }
}

// A wall along the path, 10 to either side of the plane it lies in: the path
// lies on it, and its normal points to the bend's center or away from it.
ShapePtr wall_along(const Path& path) {
  gp_Trsf down;
  down.SetTranslation(gp_Vec(0, 0, -10));
  const TopoDS_Shape foot = BRepBuilderAPI_Transform(detail::path_wire(path), down, true).Shape();
  const TopoDS_Shape wall = BRepPrimAPI_MakePrism(foot, gp_Vec(0, 0, 20)).Shape();
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer f(wall, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"F2:wall"}});
  }
  return std::make_shared<Shape>(wall, faces);
}

int planes_of(const Shape& shape) {
  int planes = 0;
  for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
    planes += BRepAdaptor_Surface(TopoDS::Face(f.Current()), false).GetType() == GeomAbs_Plane ? 1 : 0;
  }
  return planes;
}

// Along guide surfaces that are flat along the legs: the two ends, each
// leg's two upright sides, and the flat ones above and below, one for both
// legs at least.
void test_flat_guide_faces() {
  SweepSpec spec = along(bent(), bar(-15, -1, 20, 2));
  spec.guide = {{wall_along(spec.path), "F2:wall"}};
  const int planes = planes_of(*sweep(spec));
  std::printf("along flat and round guide faces: %d planes\n", planes);
  CHECK(planes >= 8);
}

// The modes that keep a profile in the plane of a path in the XY plane; the
// path is one of the two above, `beside` the same one farther out.
struct Mode {
  std::string name;
  std::function<void(SweepSpec&, const Path& beside)> set;
};

std::vector<Mode> level_modes() {
  return {
      {"guide surfaces", [](SweepSpec& spec, const Path&) { spec.guide = {{wall_along(spec.path), "F2:wall"}}; }},
      {"Frenet frame", [](SweepSpec& spec, const Path&) { spec.frenet = true; }},
      {"auxiliary curve", [](SweepSpec& spec, const Path& beside) { spec.auxiliary = beside; }},
      {"fixed binormal", [](SweepSpec& spec, const Path&) { spec.binormal = gp_Dir(0, 0, 1); }},
      {"constant binormal", [](SweepSpec& spec, const Path&) { spec.constant_binormal = gp_Dir(0, 0, 1); }},
  };
}

void test_round_a_bend_between_legs() {
  // Past the center: the legs' boxes of 30 x 30, which share a square of 5,
  // and the bar's 25 turned a quarter round between them; its 5 past the
  // center turn inside the boxes.
  const double covered = 2.0 * (2 * 30 * kLeg - 25 + kPi / 4 * 625);
  // Clear of it: the bar's middle runs 5 inside the path.
  const double clear = 2.0 * 20 * (2 * kLeg + (kRadius - 5) * kPi / 2);
  for (const Mode& mode : level_modes()) {
    SweepSpec past = along(bent(), bar(-25, -1, 30, 2));
    mode.set(past, bent(30.0));
    check_built(mode.name + ", past the center between legs", past, covered, true);
    SweepSpec before = along(bent(), bar(-15, -1, 20, 2));
    mode.set(before, bent(30.0));
    check_built(mode.name + ", clear of the center", before, clear, false);
  }
}

void test_round_a_quarter() {
  std::vector<Mode> modes = level_modes();
  modes.push_back({"auxiliary curve by its length", [](SweepSpec& spec, const Path& beside) {
                     spec.auxiliary = beside;
                     spec.curvilinear = true;
                   }});
  for (const Mode& mode : modes) {
    SweepSpec past = along(quarter(), bar(-25, -1, 30, 2));
    mode.set(past, quarter(30.0));
    check_told(mode.name + ", past the center of a quarter", past, kPast);
  }
  SweepSpec clear = along(quarter(), bar(-15, -1, 20, 2));
  clear.auxiliary = quarter(30.0);
  clear.curvilinear = true;
  check_built("auxiliary curve by its length, clear of the center", clear, 2.0 * 20 * (kRadius - 5) * kPi / 2, false);
}

// A curve 8 beside the quarter arc's path that starts outside it, passes over
// it and ends inside it: the frame towards it turns evenly by half a turn.
Path turning_curve() {
  constexpr int kPoints = 17;
  const occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, kPoints);
  for (int i = 0; i < kPoints; ++i) {
    const double angle = kPi / 2.0 * i / (kPoints - 1);
    const double r = kRadius + 8.0 * std::cos(2.0 * angle);
    points->SetValue(i + 1, gp_Pnt(r * std::cos(angle), r * std::sin(angle), 8.0 * std::sin(2.0 * angle)));
  }
  GeomAPI_Interpolate through(points, false, 1.0e-9);
  through.Perform();
  const occ::handle<Geom_BSplineCurve> spline = through.Curve();
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = spline->Degree();
  for (int i = 1; i <= spline->NbPoles(); ++i) {
    curve.poles.push_back(spline->Pole(i));
  }
  for (int i = 1; i <= spline->NbKnots(); ++i) {
    curve.knots.insert(curve.knots.end(), static_cast<std::size_t>(spline->Multiplicity(i)), spline->Knot(i));
  }
  return {{"c9", curve}};
}

// A chord beside the arc: by the fraction of the length the way to it is not
// square to the path, and the profile leans.
Path chord() { return {{"c9", leg(gp_Pnt(30, 0, 3), gp_Pnt(0, 30, 3))}}; }

void test_frames_that_turn_the_profile() {
  SweepSpec turned = along(quarter(), bar(1, -1, 29, 2));
  turned.auxiliary = turning_curve();
  check_told("bar outside the bend turned into it by an auxiliary curve", turned,
             std::string(kBend) + "20\xC2\xA0mm");

  SweepSpec leaning = along(quarter(), bar(-25, -1, 30, 2));
  leaning.constant_binormal = gp_Dir(0, 0.5, std::sqrt(0.75));
  check_told("constant binormal that leans, past the center", leaning, std::string(kBend) + "20\xC2\xA0mm");
  leaning.regions = {bar(-8, -1, 16, 2)};
  check_built("constant binormal that leans, clear of the center", leaning, std::nullopt, false);

  SweepSpec screwed = along(helix(), bar(-12, -1, 14, 2));
  screwed.frenet = true;
  check_told("Frenet frame of a helix, past the center", screwed,
             std::string("the profile reaches 12\xC2\xA0mm") + kBend + "10\xC2\xA0mm");
  // (The bar's middle on the path: its area times the length.)
  screwed.regions = {bar(-4, -1, 8, 2)};
  check_built("Frenet frame of a helix, clear of the center", screwed, 16 * length_of(helix()), false);

  SweepSpec wide = along(spatial_loop(), bar(-9, -9, 18, 18));
  check_told("the default frame along a spline in no plane", wide, kBend);
}

void test_narrowed_to_a_point() {
  SweepSpec spec = along(quarter(), named(circle_region(0, 0, 25)));
  spec.end_tip = gp_Pnt(0, kRadius, 0);
  spec.frenet = true;
  check_told("circle narrowed to a point in the Frenet frame", spec, kPast);
}

// How far the ends of the outline's edges lie from the nearest corner of the
// face, at most.
double apart(const std::vector<TopoDS_Edge>& outline, const TopoDS_Shape& face) {
  double most = 0.0;
  for (const TopoDS_Edge& edge : outline) {
    const gp_Pnt corner = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    double nearest = std::numeric_limits<double>::infinity();
    for (TopExp_Explorer v(face, TopAbs_VERTEX); v.More(); v.Next()) {
      nearest = std::min(nearest, corner.Distance(BRep_Tool::Pnt(TopoDS::Vertex(v.Current()))));
    }
    most = std::max(most, nearest);
  }
  return most;
}

void test_copies_end_at_the_end_face() {
  struct Framed {
    const char* name;
    Path path;
    detail::PipeMode mode;
    std::function<void(SweepSpec&)> set;
  };
  std::vector<Framed> all(4);
  all[0].name = "towards an auxiliary curve";
  all[0].path = quarter();
  all[0].mode.kind = detail::PipeMode::Kind::Auxiliary;
  all[0].mode.auxiliary = detail::path_wire(turning_curve());
  all[0].set = [](SweepSpec& spec) { spec.auxiliary = turning_curve(); };
  all[1].name = "towards an auxiliary curve by its length";
  all[1].path = quarter();
  all[1].mode.kind = detail::PipeMode::Kind::Auxiliary;
  all[1].mode.auxiliary = detail::path_wire(chord());
  all[1].mode.curvilinear = true;
  all[1].set = [](SweepSpec& spec) {
    spec.auxiliary = chord();
    spec.curvilinear = true;
  };
  all[2].name = "about a binormal that leans";
  all[2].path = quarter();
  all[2].mode.kind = detail::PipeMode::Kind::Binormal;
  all[2].mode.binormal = gp_Dir(0, 0.5, std::sqrt(0.75));
  all[2].set = [](SweepSpec& spec) { spec.constant_binormal = gp_Dir(0, 0.5, std::sqrt(0.75)); };
  all[3].name = "in the Frenet frame of a helix";
  all[3].path = helix();
  all[3].mode.kind = detail::PipeMode::Kind::Frenet;
  all[3].set = [](SweepSpec& spec) { spec.frenet = true; };
  for (const Framed& framed : all) {
    SweepSpec spec = along(framed.path, bar(-8, -1, 16, 2));
    framed.set(spec);
    const detail::Spine spine(detail::path_wire(framed.path));
    const gp_Ax3 at(spec.frame.origin, spine.tangent(0.0), spec.frame.x_axis);
    BRepBuilderAPI_MakePolygon outline;
    for (const auto& [x, y] : {std::pair{-8, -1}, std::pair{8, -1}, std::pair{8, 1}, std::pair{-8, 1}}) {
      outline.Add(at.Location().Translated(gp_Vec(spec.frame.x_axis) * x + gp_Vec(spec.frame.y_axis) * y));
    }
    outline.Close();
    const std::optional<detail::FramedProfile> placed =
        detail::framed_profile(spine, 0.0, framed.mode, {detail::NamedWire{outline.Wire(), {}}}, 1.0e-7);
    CHECK(placed.has_value());
    if (!placed) {
      continue;
    }
    CHECK(!placed->steady);
    CHECK(!detail::fold_in_bend(placed->copies).has_value());
    const ShapePtr built = sweep(spec);
    const std::vector<int> ends = built->find_faces("F5:end(r1)");
    CHECK(ends.size() == 1);
    if (ends.size() == 1) {
      const double off = apart(placed->copies.edges.back(), built->face(ends.front()));
      std::printf("%s: the last of %zu copies %.3e mm from the end face\n", framed.name, placed->copies.edges.size(),
                  off);
      CHECK(off < 1.0e-4);
    }
  }
}

void test_tilting_circle() {
  // Along a line of 10 a circle about it tilts by 0.05 a mm, to half a radian:
  // it goes on through its plane by the cosine of the tilt and back by 0.05 of
  // its radius, so it folds from a radius of cos(0.5) / 0.05 = 17.55 on.
  const detail::Spine spine(detail::path_wire({{"c1", leg(gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0))}}));
  for (const auto& [radius, folds] : {std::pair{17.4, false}, std::pair{17.7, true}}) {
    detail::ProfileCopies copies;
    copies.spine = &spine;
    copies.stations = {0.0, 2.5, 5.0, 7.5, 10.0};
    copies.frames = detail::follow_frames(spine, 0.0, gp_Dir(0, 1, 0), copies.stations);
    copies.angles.assign(copies.stations.size(), 0.0);
    copies.normal = gp_Dir(1, 0, 0);
    for (std::size_t i = 0; i < copies.stations.size(); ++i) {
      const gp_Ax3& frame = copies.frames[i];
      const double angle = 0.05 * copies.stations[i];
      copies.tilts.emplace_back(gp_Vec(0, 1, 0), angle);
      const gp_Ax3 tilted = frame.Rotated(gp_Ax1(frame.Location(), frame.YDirection()), angle);
      copies.edges.push_back(
          {BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(tilted.Location(), tilted.Direction()), radius)).Edge()});
    }
    const std::optional<detail::BendFold> fold = detail::fold_in_bend(copies);
    CHECK(fold.has_value() == folds);
    CHECK(!fold || (!fold->bend.has_value() && fold->at.X() > 7.5));
  }
}

void test_screwed_through_the_axis() {
  // A rectangle in the plane through the helix's axis from `inner` to 8: the
  // screw motion takes what lies past the axis back through it.
  const detail::Spine spine(detail::path_wire(helix()));
  const double per_length = 1.0 / std::sqrt(50.0);
  const auto motion = [per_length](double s) {
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), s * per_length);
    gp_Trsf rise;
    rise.SetTranslation(gp_Vec(0, 0, 5.0 * s * per_length));
    return rise * turn;
  };
  for (const auto& [inner, folds] : {std::pair{0.05, false}, std::pair{0.0, false}, std::pair{-0.05, true}}) {
    const TopoDS_Wire outline = BRepBuilderAPI_MakePolygon(gp_Pnt(inner, 0, -1), gp_Pnt(8, 0, -1), gp_Pnt(8, 0, 1),
                                                           gp_Pnt(inner, 0, 1), true)
                                    .Wire();
    const std::optional<detail::FramedProfile> placed =
        detail::moved_profile(spine, 0.0, motion, {detail::NamedWire{outline, {}}}, 1.0e-4);
    CHECK(placed.has_value());
    if (placed) {
      const bool found = detail::fold_in_bend(placed->copies).has_value();
      std::printf("screwed from %.2f: folds %d\n", inner, int(found));
      CHECK(found == folds);
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sweep_framed_folds) {
  test::guarded("round a bend between legs", test::test_round_a_bend_between_legs);
  test::guarded("flat guide faces", test::test_flat_guide_faces);
  test::guarded("round a quarter", test::test_round_a_quarter);
  test::guarded("frames that turn the profile", test::test_frames_that_turn_the_profile);
  test::guarded("narrowed to a point", test::test_narrowed_to_a_point);
  test::guarded("copies end at the end face", test::test_copies_end_at_the_end_face);
  test::guarded("tilting circle", test::test_tilting_circle);
  test::guarded("screwed through the axis", test::test_screwed_through_the_axis);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("sweep framed folds: all checks passed\n");
  return 0;
}
