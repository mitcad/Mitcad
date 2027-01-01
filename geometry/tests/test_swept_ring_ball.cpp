// SPDX-License-Identifier: MIT
// A ball and a ring swept along an ellipse, joined, cut and intersected
// (mitcad#7741). A reported design ended MitCad on Linux while it opened, in
// the merge of faces and edges after such a Join: the C library found its
// heap damaged when the merge asked for memory. The writes that damaged it
// were OCCT's, inserting knots into a border curve of the ring's surface (port
// patch 7741; geometry.port.7741 has them by themselves, as whether a ring
// shows them hangs on the last digits of where its surface starts). The bodies
// here are built as that design builds them, with MitCad's own sweep and
// revolution, in the reported sizes:
//
// - join_cut_intersect: each operation once, against the volumes that the two
//   bodies and their union must add up to, each result one valid solid with
//   the faces' names. The ctest geometry.swept_ring_ball_memory runs this
//   part under valgrind, where it is installed: a write outside a block, or
//   to one already freed, fails there with the place that made it, also
//   when nothing goes wrong that a plain run would notice.
// - join_cut_intersect_beside_a_knot (mitcad#8179): the same of a drum and a
//   round post, the drum's side a periodic B-spline over a whole turn that
//   starts a last digit or a few beside a knot, where the ring's comes to only
//   by chance; made anew three times from each start, with the heap's own
//   check after each on Windows, where the reports of such ends came from. The
//   valgrind run has this part too, by its name.
// - older_start: the ring as MitCad before 0.97 made it, each side in two
//   faces, for the designs saved then; the same solid, also with the ball
//   joined.
// - beside_a_mesher: the operations again and again while another thread
//   copies and meshes another body, as the application meshes the bodies that
//   are done while it computes the next; the results the same each time.

#include <array>
#include <atomic>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <thread>
#include <vector>

#ifdef _WIN32
#include <malloc.h>
#endif

#include <BRepCheck_Analyzer.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrim_Cylinder.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <Standard_Handle.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/revolve.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/sketch_ref.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The ring's path: an ellipse about the origin in the xy plane.
constexpr double kMajor = 27.4;
constexpr double kMinor = 22.4;
// Its profile, in the xz plane at the path's start (-kMajor, 0, 0): an arc
// bulging outwards through the start, a small arc tangent to it at each end,
// and straight lines at the top, the bottom and the ring's inside.
constexpr double kBulge = 18.0;
constexpr double kCorner = 5.0;
constexpr double kHalfHeight = 9.0;
constexpr double kBeside = 2.0; // the small arcs end this far outside their centres
constexpr double kDepth = 11.5;
// The ball, its centre, and the radius of the flat that cuts it off along y.
constexpr double kBall = 14.0;
constexpr double kBallY = 17.9;
constexpr double kBallZ = 3.0;
constexpr double kFlat = 12.0;

// mm3: the ring and the union as OCCT's own pipe and fuse of the same
// curves give them.
constexpr double kRingVolume = 22554.7;
constexpr double kUnionVolume = 27826.6;
constexpr double kSwept = 1e-4;  // relative: another sweep's approximation of the walls
constexpr double kAddsUp = 1e-5; // relative: the sums of the results' volumes

// The ball's: the ball up to the flat, `h` past its centre.
double ball_volume() {
  const double h = std::sqrt(kBall * kBall - kFlat * kFlat);
  return kPi * (kBall * kBall * (h + kBall) - (h * h * h + kBall * kBall * kBall) / 3.0);
}

Segment line(const std::string& name, const gp_Pnt2d& start, const gp_Pnt2d& end) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Line;
  segment.start = start;
  segment.end = end;
  return segment;
}

Segment arc(const std::string& name, const gp_Pnt2d& center, double radius, double from, double to) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Arc;
  segment.center = center;
  segment.radius = radius;
  segment.start_angle = from;
  segment.end_angle = to;
  return segment;
}

Region region(const std::vector<Segment>& segments) {
  Loop loop;
  loop.segments = segments;
  Region made;
  made.name = "r1";
  made.loops.push_back(loop);
  return made;
}

const std::vector<std::string>& ring_sides() {
  static const std::vector<std::string> names{"top", "upper", "bulge", "lower", "bottom", "inside"};
  return names;
}

// The path's centre lies `off_plane` from the profile's plane along y. With
// `older` the ring is made as before MitCad 0.97.
ShapePtr ring(double off_plane = 0.0, bool older = false) {
  // The bulge's centre, and the upper small arc's: inside the bulge by its
  // radius, its end at the top kBeside further out.
  const double center = kBulge - kMajor;
  const double up = std::sqrt(kCorner * kCorner - kBeside * kBeside);
  const double z = kHalfHeight - up;
  const double reach = kBulge - kCorner;
  const double x = center - std::sqrt(reach * reach - z * z);
  const double tangent = std::asin(z / reach); // the contact's turn from -x
  const double ends = std::atan2(up, -kBeside);
  const double inside = kDepth - kMajor;
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = {region({
      line("top", gp_Pnt2d(inside, kHalfHeight), gp_Pnt2d(x - kBeside, kHalfHeight)),
      arc("upper", gp_Pnt2d(x, z), kCorner, ends, kPi - tangent),
      arc("bulge", gp_Pnt2d(center, 0.0), kBulge, kPi - tangent, kPi + tangent),
      arc("lower", gp_Pnt2d(x, -z), kCorner, kPi + tangent, 2.0 * kPi - ends),
      line("bottom", gp_Pnt2d(x - kBeside, -kHalfHeight), gp_Pnt2d(inside, -kHalfHeight)),
      line("inside", gp_Pnt2d(inside, -kHalfHeight), gp_Pnt2d(inside, kHalfHeight)),
  })};
  ModelCurve ellipse;
  ellipse.kind = ModelCurveKind::Conic;
  ellipse.center = gp_Pnt(0.0, off_plane, 0.0);
  ellipse.normal = gp_Dir(0.0, 0.0, 1.0);
  ellipse.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  ellipse.major = kMajor;
  ellipse.minor = kMinor;
  ellipse.first = 0.0;
  ellipse.last = 2.0 * kPi;
  ellipse.closed = true;
  spec.path = {{"c2", ellipse}};
  spec.extent1 = 1.0; // once round from the start, nothing backwards
  spec.extent2 = 0.0;
  spec.older_start = older;
  return sweep(spec);
}

ShapePtr ball() {
  // Half the ball's section in the yz plane, turned about its straight side.
  const double flat = std::sqrt(kBall * kBall - kFlat * kFlat);
  RevolveSpec spec;
  spec.feature = "F9";
  spec.frame.origin = gp_Pnt(0.0, kBallY, kBallZ);
  spec.frame.x_axis = gp_Dir(0.0, 1.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = {region({
      arc("round", gp_Pnt2d(0.0, 0.0), kBall, std::atan2(kFlat, flat), kPi),
      line("axis", gp_Pnt2d(-kBall, 0.0), gp_Pnt2d(flat, 0.0)),
      line("flat", gp_Pnt2d(flat, 0.0), gp_Pnt2d(flat, kFlat)),
  })};
  spec.axis = gp_Ax1(gp_Pnt(0.0, kBallY, kBallZ), gp_Dir(0.0, 1.0, 0.0));
  spec.angle1 = 2.0 * kPi;
  return revolve(spec);
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int n = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// The operation's one piece, a valid solid; null after a failed check.
ShapePtr one_solid(BooleanOp op, const Shape& target, const Shape& tool) {
  // (Qualified: Windows' headers have a type `boolean`.)
  const BooleanResult result = mitcad::geometry::boolean(op, {&target}, tool);
  CHECK(result.pieces.size() == 1);
  if (result.pieces.size() != 1) {
    return nullptr;
  }
  const ShapePtr piece = result.pieces.front().shape;
  CHECK(count(piece->occt(), TopAbs_SOLID) == 1);
  CHECK(BRepCheck_Analyzer(piece->occt()).IsValid());
  return piece;
}

void test_join_cut_intersect() {
  const ShapePtr target = ring();
  const ShapePtr tool = ball();
  const double whole = volume(*target);
  const double added = volume(*tool);
  CHECK_NEAR_TOL(whole, kRingVolume, kSwept);
  CHECK_NEAR_TOL(added, ball_volume(), 1e-6);
  const int faces = count(target->occt(), TopAbs_FACE);

  const ShapePtr joined = one_solid(BooleanOp::Join, *target, *tool);
  const ShapePtr cut = one_solid(BooleanOp::Cut, *target, *tool);
  const ShapePtr common = one_solid(BooleanOp::Intersect, *target, *tool);
  if (!joined || !cut || !common) {
    return;
  }
  CHECK_NEAR_TOL(volume(*joined), kUnionVolume, kSwept);
  CHECK_NEAR_TOL(volume(*joined) + volume(*common), whole + added, kAddsUp);
  CHECK_NEAR_TOL(volume(*cut) + volume(*common), whole, kAddsUp);
  // What later features refer to is there by its name: every side of the
  // ring, the ball's round side and its flat.
  for (const std::string& name : ring_sides()) {
    CHECK(!joined->find_faces("F5:side(" + name + ")").empty());
    CHECK(!cut->find_faces("F5:side(" + name + ")").empty());
  }
  CHECK(!joined->find_faces("F9:side(round)").empty());
  CHECK(!joined->find_faces("F9:side(flat)").empty());
  CHECK(!cut->find_faces("F9:side(round)").empty());
  // The operations left their inputs as they were.
  CHECK(count(target->occt(), TopAbs_FACE) == faces);
  CHECK_NEAR_TOL(volume(*target), whole, 1e-12);
  CHECK_NEAR_TOL(volume(*tool), added, 1e-12);
}

// The turns of a wall that start beside a knot (mitcad#8179): a round post
// joined, cut and intersected with a drum whose side is one face on a periodic
// B-spline, trimmed to a whole turn as OCCT's merge of faces trims one. The
// drum's rims are of two edges each, which the merge after the operation makes
// one. The new edge has no curve on the side and is projected on it, and being
// kRimOff outside it, also on the side's borders, which are boxed for that over
// the whole turn.
constexpr double kTurn = 2.0 * kPi; // the period
constexpr double kDrum = 30.0;
constexpr double kDrumHeight = 20.0;
constexpr double kRimOff = 3.0e-6;
constexpr double kRimSlack = 1.0e-5; // the tolerance of the rims and the seam
constexpr double kPost = 8.0;
constexpr double kPostBelow = 6.0; // it starts this far below the drum
constexpr double kPostTop = 12.0;
constexpr double kPostAt = 0.45 * kTurn; // its axis on the side, where the rims are parted

// A circle's four quarters as cubics, their lengths and radii equal, some
// 0.03 % off the circle: knots evenly over the period, of multiplicity 2.
const double kHandle = 4.0 / 3.0 * (std::sqrt(2.0) - 1.0);

// The area inside it, over the radius squared.
double outline_area() { return 2.0 + 12.0 / 5.0 * kHandle - 3.0 / 5.0 * kHandle * kHandle; }

constexpr int kOutlineKnots = 5;
constexpr int kOutlinePoles = 8;

gp_Pnt outline_pole(int i, double radius, double z) {
  constexpr std::array<double, 4> kCos{1.0, 0.0, -1.0, 0.0};
  constexpr std::array<double, 4> kSin{0.0, 1.0, 0.0, -1.0};
  const std::size_t quarter = static_cast<std::size_t>(i / 2);
  const double along = i % 2 == 0 ? -kHandle : kHandle; // before the knot, after it
  return gp_Pnt(radius * (kCos[quarter] - along * kSin[quarter]), radius * (kSin[quarter] + along * kCos[quarter]), z);
}

NCollection_Array1<double> outline_knots() {
  NCollection_Array1<double> knots(1, kOutlineKnots);
  for (int i = 0; i < kOutlineKnots; ++i) {
    knots.SetValue(i + 1, kTurn * i / (kOutlineKnots - 1));
  }
  return knots;
}

NCollection_Array1<int> outline_mults() {
  NCollection_Array1<int> mults(1, kOutlineKnots);
  mults.Init(2);
  return mults;
}

occ::handle<Geom_BSplineCurve> outline(double radius, double z) {
  NCollection_Array1<gp_Pnt> poles(1, kOutlinePoles);
  for (int i = 0; i < kOutlinePoles; ++i) {
    poles.SetValue(i + 1, outline_pole(i, radius, z));
  }
  return new Geom_BSplineCurve(poles, outline_knots(), outline_mults(), 3, true);
}

// The knot `knot` (from 0) of the outline moved by `digits` last digits.
double beside_knot(int knot, int digits) {
  double value = kTurn * knot / (kOutlineKnots - 1);
  const double towards = digits < 0 ? -kTurn : 2.0 * kTurn;
  for (int i = 0; i < std::abs(digits); ++i) {
    value = std::nextafter(value, towards);
  }
  return value;
}

// A line in the side's u and v.
occ::handle<Geom2d_Curve> line_on_side(double u, double v, double du, double dv) {
  return new Geom2d_Line(gp_Pnt2d(u, v), gp_Dir2d(du, dv));
}

// The drum, its side's turn and its seam at the parameter `start`.
ShapePtr drum(double start) {
  const double end = start + kTurn;
  const double parted = kPostAt > start ? kPostAt : kPostAt + kTurn;

  NCollection_Array2<gp_Pnt> net(1, kOutlinePoles, 1, 2);
  for (int i = 0; i < kOutlinePoles; ++i) {
    net.SetValue(i + 1, 1, outline_pole(i, kDrum, 0.0));
    net.SetValue(i + 1, 2, outline_pole(i, kDrum, kDrumHeight));
  }
  NCollection_Array1<double> up(1, 2);
  up.SetValue(1, 0.0);
  up.SetValue(2, kDrumHeight);
  NCollection_Array1<int> up_mults(1, 2);
  up_mults.Init(2);
  const occ::handle<Geom_BSplineSurface> all_round =
      new Geom_BSplineSurface(net, outline_knots(), up, outline_mults(), up_mults, 3, 1, true, false);
  const occ::handle<Geom_Surface> wall = new Geom_RectangularTrimmedSurface(all_round, start, end, true);

  BRep_Builder builder;
  TopoDS_Face side;
  builder.MakeFace(side, wall, Precision::Confusion());
  const auto vertex = [&](double u, double z) {
    TopoDS_Vertex made;
    builder.MakeVertex(made, wall->Value(u, z), 2.0 * kRimSlack);
    return made;
  };
  const auto ended = [&](TopoDS_Edge& edge, const TopoDS_Vertex& from, const TopoDS_Vertex& to, double first,
                         double last) {
    builder.Range(edge, first, last);
    builder.Add(edge, from.Oriented(TopAbs_FORWARD));
    builder.Add(edge, to.Oriented(TopAbs_REVERSED));
  };
  // A rim's two edges, from the seam and back to it.
  const auto rim = [&](double z, const TopoDS_Vertex& seam, const TopoDS_Vertex& middle) {
    const occ::handle<Geom_Curve> curve = outline(kDrum + kRimOff, z);
    std::array<TopoDS_Edge, 2> halves;
    for (TopoDS_Edge& half : halves) {
      builder.MakeEdge(half, curve, kRimSlack);
      builder.UpdateEdge(half, line_on_side(0.0, z, 1.0, 0.0), side, kRimSlack);
    }
    ended(halves[0], seam, middle, start, parted);
    ended(halves[1], middle, seam, parted, end);
    return halves;
  };
  const TopoDS_Vertex low = vertex(start, 0.0);
  const TopoDS_Vertex high = vertex(start, kDrumHeight);
  const std::array<TopoDS_Edge, 2> bottom_rim = rim(0.0, low, vertex(parted, 0.0));
  const std::array<TopoDS_Edge, 2> top_rim = rim(kDrumHeight, high, vertex(parted, kDrumHeight));
  TopoDS_Edge seam;
  const occ::handle<Geom_Curve> upright = new Geom_Line(wall->Value(start, 0.0), gp_Dir(0.0, 0.0, 1.0));
  builder.MakeEdge(seam, upright, kRimSlack);
  builder.UpdateEdge(seam, line_on_side(end, 0.0, 0.0, 1.0), line_on_side(start, 0.0, 0.0, 1.0), side, kRimSlack);
  ended(seam, low, high, 0.0, kDrumHeight);

  const auto bounded = [&](TopoDS_Face& face, const std::vector<TopoDS_Shape>& edges) {
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    for (const TopoDS_Shape& edge : edges) {
      builder.Add(wire, edge);
    }
    wire.Closed(true);
    builder.Add(face, wire);
  };
  bounded(side, {bottom_rim[0], bottom_rim[1], seam, top_rim[1].Reversed(), top_rim[0].Reversed(), seam.Reversed()});
  const auto cap = [&](double z, const std::array<TopoDS_Edge, 2>& edges) {
    TopoDS_Face face;
    const occ::handle<Geom_Surface> plane = new Geom_Plane(gp_Pnt(0.0, 0.0, z), gp_Dir(0.0, 0.0, 1.0));
    builder.MakeFace(face, plane, Precision::Confusion());
    bounded(face, {edges[0], edges[1]});
    return face;
  };
  const TopoDS_Face bottom = cap(0.0, bottom_rim);
  const TopoDS_Face top = cap(kDrumHeight, top_rim);
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  builder.Add(shell, side);
  builder.Add(shell, bottom.Reversed());
  builder.Add(shell, top);
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  return std::make_shared<Shape>(
      solid, std::vector<Shape::NamedFace>{{side, {"F5:side(wall)"}}, {bottom, {"F5:start"}}, {top, {"F5:end"}}});
}

ShapePtr post() {
  const gp_Pnt at = outline(kDrum, -kPostBelow)->Value(kPostAt);
  BRepPrimAPI_MakeCylinder maker(gp_Ax2(at, gp_Dir(0.0, 0.0, 1.0)), kPost, kPostBelow + kPostTop);
  const TopoDS_Shape solid = maker.Shape();
  return std::make_shared<Shape>(solid,
                                 std::vector<Shape::NamedFace>{{maker.Cylinder().LateralFace(), {"F9:side(post)"}},
                                                               {maker.Cylinder().BottomFace(), {"F9:start"}},
                                                               {maker.Cylinder().TopFace(), {"F9:end"}}});
}

// Whether the heap's own check finds it whole: on Windows, where a block
// written past its end is found when it is given back. (On Linux
// geometry.swept_ring_ball_memory looks at each write.)
bool heap_sound() {
#ifdef _WIN32
  return _heapchk() == _HEAPOK;
#else
  return true;
#endif
}

void test_join_cut_intersect_beside_a_knot() {
  constexpr int kRebuilds = 3;
  // Starts from which the box of the borders wrote past its arrays before the
  // port patch 7741: one knot and three poles more than counted from the first
  // and the last, a pole more from the second.
  constexpr std::array<std::array<int, 2>, 3> kStarts{{{{1, 5}}, {{3, -1}}, {{3, 1}}}};
  const double whole = outline_area() * kDrum * kDrum * kDrumHeight;
  const double added = kPi * kPost * kPost * (kPostBelow + kPostTop);
  // The post's part in the drum: the lens of two circles, the one's centre on
  // the other.
  const double lens = kPost * kPost * std::acos(kPost / (2.0 * kDrum)) +
                      kDrum * kDrum * std::acos(1.0 - kPost * kPost / (2.0 * kDrum * kDrum)) -
                      0.5 * kPost * std::sqrt(4.0 * kDrum * kDrum - kPost * kPost);
  constexpr double kNotRound = 3e-3; // relative: the outline is not quite a circle

  for (const std::array<int, 2>& at : kStarts) {
    const double start = beside_knot(at[0], at[1]);
    for (int rebuild = 0; rebuild < kRebuilds; ++rebuild) {
      {
        const ShapePtr target = drum(start);
        const ShapePtr tool = post();
        CHECK(BRepCheck_Analyzer(target->occt()).IsValid());
        CHECK_NEAR_TOL(volume(*target), whole, kAddsUp);
        CHECK_NEAR_TOL(volume(*tool), added, kAddsUp);

        const auto made = [&](BooleanOp op, const std::vector<std::string>& names) {
          const int searches = ShapeAnalysis_Surface::ThreadStepCounts().Whole;
          const ShapePtr piece = one_solid(op, *target, *tool);
          if (!piece) {
            return piece;
          }
          // The merge projected an edge on the side.
          CHECK(ShapeAnalysis_Surface::ThreadStepCounts().Whole > searches);
          for (const std::string& name : names) {
            CHECK(piece->find_faces(name).size() == 1);
          }
          // The side is still the turn from beside the knot.
          for (const int face : piece->find_faces("F5:side(wall)")) {
            double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
            BRep_Tool::Surface(piece->face(face))->Bounds(u1, u2, v1, v2);
            CHECK(std::abs(u1 - start) < 1e-12);
          }
          return piece;
        };
        const ShapePtr joined =
            made(BooleanOp::Join, {"F5:side(wall)", "F5:start", "F5:end", "F9:side(post)", "F9:start", "F9:end"});
        const ShapePtr cut = made(BooleanOp::Cut, {"F5:side(wall)", "F5:start", "F5:end", "F9:side(post)", "F9:end"});
        const ShapePtr common = made(BooleanOp::Intersect, {"F5:side(wall)", "F5:start", "F9:side(post)", "F9:end"});
        if (!joined || !cut || !common) {
          return;
        }
        CHECK_NEAR_TOL(volume(*common), lens * kPostTop, kNotRound);
        CHECK_NEAR_TOL(volume(*joined) + volume(*common), whole + added, kAddsUp);
        CHECK_NEAR_TOL(volume(*cut) + volume(*common), whole, kAddsUp);
        // The top rim, which the post does not reach, is one edge now, and
        // still two in the drum.
        for (const ShapePtr& piece : {joined, cut}) {
          for (const int face : piece->find_faces("F5:end")) {
            CHECK(count(piece->face(face), TopAbs_EDGE) == 1);
          }
        }
        for (const int face : target->find_faces("F5:end")) {
          CHECK(count(target->face(face), TopAbs_EDGE) == 2);
        }
        CHECK_NEAR_TOL(volume(*target), whole, kAddsUp);
        CHECK_NEAR_TOL(volume(*tool), added, kAddsUp);
      }
      // The bodies and the merge's curves are given back.
      CHECK(heap_sound());
    }
  }
}

// A path whose start lies a rounding off the profile's plane, as the reported
// one's does, ends on the plane's other side, by the last digits of a sine.
void test_older_start() {
  constexpr double kRounding = -1.0e-30;
  const std::string bulge = "F5:side(bulge)";
  const ShapePtr now = ring(kRounding);
  const ShapePtr older = ring(kRounding, true);
  // Now one face to a side, then two, cut half way round.
  CHECK(now->find_faces(bulge).size() == 1);
  CHECK(older->find_faces(bulge).size() == 2);
  CHECK(older->find_faces(bulge + "#0").size() == 1);
  CHECK(older->find_faces(bulge + "#1").size() == 1);
  CHECK(count(older->occt(), TopAbs_SOLID) == 1);
  CHECK(BRepCheck_Analyzer(older->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*now), kRingVolume, kSwept);
  CHECK_NEAR_TOL(volume(*older), kRingVolume, kSwept);
  // A path that starts on the plane itself was one piece then too.
  CHECK(ring(0.0, true)->find_faces(bulge).size() == 1);
  // The ball lies on one half of the ring alone; the other stays a face.
  if (const ShapePtr joined = one_solid(BooleanOp::Join, *older, *ball())) {
    CHECK_NEAR_TOL(volume(*joined), kUnionVolume, kSwept);
    CHECK(joined->find_faces(bulge).size() >= 2);
  }
}

void test_beside_a_mesher() {
  constexpr int kTimes = 10;
  const ShapePtr target = ring();
  const ShapePtr tool = ball();
  const ShapePtr other = ring(); // a body of its own, sharing nothing with them

  std::atomic<bool> done{false};
  std::atomic<int> meshed{0};
  std::atomic<int> unmeshed{0};
  std::thread mesher([&other, &done, &meshed, &unmeshed] {
    do {
      try {
        const ShapePtr copy = independent_copy(*other);
        const BRepMesh_IncrementalMesh mesh(copy->occt(), 0.05, false, 0.3, false);
        if (!mesh.IsDone()) {
          ++unmeshed;
        }
      } catch (...) {
        ++unmeshed;
      }
      ++meshed;
    } while (!done.load());
  });

  // (A failure that throws must not leave the thread running.)
  try {
    for (const BooleanOp op : {BooleanOp::Join, BooleanOp::Cut, BooleanOp::Intersect}) {
      int faces = 0;
      double held = 0.0;
      for (int i = 0; i < kTimes; ++i) {
        const ShapePtr piece = one_solid(op, *target, *tool);
        if (!piece) {
          break;
        }
        if (i == 0) {
          faces = count(piece->occt(), TopAbs_FACE);
          held = volume(*piece);
        } else {
          CHECK(count(piece->occt(), TopAbs_FACE) == faces);
          CHECK_NEAR_TOL(volume(*piece), held, 1e-9);
        }
      }
    }
  } catch (...) {
    done = true;
    mesher.join();
    throw;
  }
  done = true;
  mesher.join();
  CHECK(meshed.load() > 0);
  CHECK(unmeshed.load() == 0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(swept_ring_ball) {
  test::guarded("join_cut_intersect", test::test_join_cut_intersect);
  test::guarded("join_cut_intersect_beside_a_knot", test::test_join_cut_intersect_beside_a_knot);
  test::guarded("older_start", test::test_older_start);
  test::guarded("beside_a_mesher", test::test_beside_a_mesher);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("a ball and a ring swept along an ellipse, joined, cut and intersected: ok\n");
  return 0;
}
