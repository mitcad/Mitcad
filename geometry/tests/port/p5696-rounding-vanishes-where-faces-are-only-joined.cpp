// SPDX-License-Identifier: MIT
// Port patch 5696: a rounding vanishes along an edge where it would touch one
// of the edge's faces outside that face, the faces only joined there within
// the edge's tolerance.
//
// A tube lies in a plate's top, or the plate slopes down along a tube, and the
// tube's part ends in a flat end at x = 0. Up to the point P (the origin) the
// tube meets the top in a crease; from P on the end passes the crease by a hair
// and leaves a face of a few micrometres' height there. That face is taken out
// and the faces beside it are sewn, as Fillet does with narrow faces: one
// "joined" edge goes on from the crease, and the line where the two surfaces
// meet lies beyond it, off the tube's face. The tube is tilted, so that the
// rounding is walked, as where two tubes meet. Or it lies along the crease, or a
// plane is in its place: the rounding is a cylinder then (W-282).
//
// Both edges are given. A rounding with a radius has no place along the joined
// edge while its contact, R tan(a / 2) from that line, lies off the tube's
// face: the contour leaves the edge out and the rounding ends in a point at P.
// Without the patch the walk went on along it and nothing was built.
//
// A cylinder ends in a point as well: its last piece is bent to P, a second face,
// and the rest stays the cylinder. Before, its end was left to the corner: not
// valid in a valley, of two planes at radius 1, along a tube at 0.3 too.
//
// The patch's two limits: the faces at most a tenth of a radian apart, all along
// the joined edge and at its ends, and the contact off the face.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTube   = 60.0; // the tube's radius
constexpr double kTurn   = 0.1;  // from the crease to the joined edge, at P
constexpr double kBeyond = 1.5;  // the joined edge's length
constexpr double kLong   = 20.0;
constexpr double kWide   = 12.0;
constexpr double kDeep   = 10.0; // a plane's body under it, deeper than the room it is cut to

// Rib: the tube rises from the top, a valley between them. Slope: the top falls
// away along the tube, a ridge.
enum class Kind { Rib, Slope };

struct Case {
  Kind   kind;
  double angle; // between the top and the tube at P
  double skew;  // the tube's axis against the crease
  bool   flat;  // a plane in the tube's place
};

// The two geometries, their faces at `angle` at P.
Case rib(double angle) { return {Kind::Rib, angle, -0.5, false}; }
Case slope(double angle) { return {Kind::Slope, angle, 0.2, false}; }

// The same with the tube along the crease, and with a plane.
Case rib_along(double angle) { return {Kind::Rib, angle, 0.0, false}; }
Case slope_along(double angle) { return {Kind::Slope, angle, 0.0, false}; }
Case plane_up(double angle) { return {Kind::Rib, angle, 0.0, true}; }
Case plane_down(double angle) { return {Kind::Slope, angle, 0.0, true}; }

class Joint {
public:
  explicit Joint(const Case& given) : cylindrical(given.skew == 0.0), kind_(given.kind), flat_(given.flat) {
    const gp_Vec line  = gp_Vec(-kTurn, 1.0, 0.0).Normalized();
    const gp_Vec out   = gp_Vec(1.0, kTurn, 0.0).Normalized();
    const double tilt  = kind_ == Kind::Slope ? -given.angle : given.angle;
    up_                = gp_Vec(0.0, 0.0, std::cos(tilt)) - out * std::sin(tilt);
    const gp_Vec along = out * std::cos(tilt) + gp_Vec(0.0, 0.0, std::sin(tilt));
    axis_              = line * std::cos(given.skew) + along * std::sin(given.skew);
    middle_            = gp_Pnt(0.0, 0.0, 0.0).Translated(up_ * -kTube);

    const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-kWide, -kLong, -5.0), gp_Pnt(kWide, kBeyond, 0.0)).Shape();
    const TopoDS_Shape room  = BRepPrimAPI_MakeBox(gp_Pnt(0.0, -kLong, -3.0), gp_Pnt(kWide, kBeyond, 4.0)).Shape();
    const gp_Ax2       start(middle_.Translated(axis_ * -kTube), gp_Dir(axis_), gp_Dir(0.0, 0.0, -1.0));
    const gp_Vec       half  = (line + up_.Crossed(line)) * (2.0 * kLong);
    const gp_Ax2       below(gp_Pnt(0.0, 0.0, 0.0).Translated(up_ * -kDeep - half), gp_Dir(up_), gp_Dir(line));
    const TopoDS_Shape tube  = flat_ ? BRepPrimAPI_MakeBox(below, 4.0 * kLong, 4.0 * kLong, kDeep).Shape()
                                     : BRepPrimAPI_MakeCylinder(start, kTube, 2.0 * kTube).Shape();
    const TopoDS_Shape whole = kind_ == Kind::Slope
                                 ? BRepAlgoAPI_Cut(plate, BRepAlgoAPI_Cut(room, tube).Shape()).Shape()
                                 : BRepAlgoAPI_Fuse(plate, BRepAlgoAPI_Common(room, tube).Shape()).Shape();
    ShapeUpgrade_UnifySameDomain merged(whole, true, true, false);
    merged.Build();
    BRepBuilderAPI_Sewing sewing(0.05);
    for (TopExp_Explorer face(merged.Shape(), TopAbs_FACE); face.More(); face.Next()) {
      if (port::area_of(face.Current()) > 0.1) { // not the narrow one
        sewing.Add(face.Current());
      }
    }
    sewing.Perform();
    const TopExp_Explorer shell(sewing.SewedShape(), TopAbs_SHELL);
    CHECK(shell.More());
    body = BRepBuilderAPI_MakeSolid(TopoDS::Shell(shell.Current())).Solid();
    CHECK(port::valid(body));

    std::vector<TopoDS_Edge> creases, joints;
    for (const TopoDS_Edge& edge : port::edges_where(body, [](const gp_Pnt&) { return true; })) {
      TopoDS_Vertex a, b;
      TopExp::Vertices(edge, a, b);
      const gp_Pnt p(0.0, 0.0, 0.0), pa = BRep_Tool::Pnt(a), pb = BRep_Tool::Pnt(b);
      if (std::min(pa.Distance(p), pb.Distance(p)) < 0.01) {
        (pa.Y() + pb.Y() < 0.0 ? creases : joints).push_back(edge);
      }
    }
    CHECK(creases.size() == 1 && joints.size() == 1);
    crease = creases.front();
    joined = joints.front();
  }

  // The angle between the two faces at y on the joined edge.
  double angle_at(double y) const { return normal(gp_Pnt(0.0, y, height(y))).Angle(gp_Vec(0.0, 0.0, 1.0)); }

  // The radius up to which the contact lies off the tube's face at the joined
  // edge's quarter points: there R tan(a / 2) is the distance from the edge of
  // the line where the top and the tube's tangent plane meet.
  double largest_radius() const {
    double largest = 1.0e9;
    for (const double part : {0.25, 0.5, 0.75}) {
      const double y = part * kBeyond, z = height(y);
      const gp_Vec n      = normal(gp_Pnt(0.0, y, z));
      const gp_Vec inward = gp_Vec(0.0, 1.0, -n.Y() / n.Z()).Normalized().Crossed(n);
      largest             = std::min(largest, std::abs(z / inward.Z()) / std::tan(0.5 * angle_at(y)));
    }
    return largest;
  }

  // What a rounding of the crease alone adds or takes away, its ends left out:
  // R^2 (tan(a / 2) - a / 2) over the crease's length.
  double expected(double radius) const {
    constexpr int                 kSteps = 200;
    double                        first = 0.0, last = 0.0, sum = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(crease, first, last);
    const double                  step  = (last - first) / kSteps;
    for (int i = 0; i < kSteps; ++i) {
      const double half = 0.5 * normal(curve->Value(first + (i + 0.5) * step)).Angle(gp_Vec(0.0, 0.0, 1.0));
      sum += (std::tan(half) - half) * curve->Value(first + i * step).Distance(curve->Value(first + (i + 1) * step));
    }
    return radius * radius * sum;
  }

  const char* name() const {
    if (flat_) {
      return kind_ == Kind::Rib ? "plane up" : "plane down";
    }
    if (cylindrical) {
      return kind_ == Kind::Rib ? "rib along" : "slope along";
    }
    return kind_ == Kind::Rib ? "rib" : "slope";
  }

  // The crease's rounding is a cylinder, its faces two planes or a plane and a
  // tube along it.
  bool         cylindrical;
  TopoDS_Shape body;
  TopoDS_Edge  crease, joined;

private:
  gp_Vec from_axis(const gp_Pnt& p) const {
    const gp_Vec d(middle_, p);
    return d - axis_ * d.Dot(axis_);
  }
  gp_Vec normal(const gp_Pnt& p) const { return flat_ ? up_ : from_axis(p).Normalized(); }
  bool   under(const gp_Pnt& p) const {
    return flat_ ? gp_Vec(gp_Pnt(0.0, 0.0, 0.0), p).Dot(up_) < 0.0 : from_axis(p).Magnitude() < kTube;
  }

  // The tube's or the plane's height over the top in the plane of the flat end.
  double height(double y) const {
    double low = -1.0, high = 1.0;
    for (int i = 0; i < 60; ++i) {
      const double middle = 0.5 * (low + high);
      (under(gp_Pnt(0.0, y, middle)) ? low : high) = middle;
    }
    return 0.5 * (low + high);
  }

  Kind   kind_;
  bool   flat_;
  gp_Vec up_; // the tube's normal at P
  gp_Vec axis_;
  gp_Pnt middle_;
};

enum class First { Crease, Joined };

// The faces that are a cylinder of this radius.
int cylinders_of(const TopoDS_Shape& shape, double radius) {
  int count = 0;
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(face.Current()));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - radius) < 1.0e-9) {
      ++count;
    }
  }
  return count;
}

// Both edges rounded. `vanishes`: the contour leaves the joined edge out, and
// the rounding of the crease is built, one face that ends in a point at P, or a
// cylinder and the piece that ends in the point.
// Otherwise the joined edge is in the contour as without the patch, and no
// valid body with another volume may come out.
void check_rounded(const Joint& joint, double radius, bool vanishes, First first = First::Crease) {
  BRepFilletAPI_MakeFillet                               fillet(joint.body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  given.Add(joint.crease);
  given.Add(joint.joined);
  fillet.StopChainsAtTurns(given);
  std::vector<TopoDS_Edge> edges = {joint.crease, joint.joined};
  if (first == First::Joined) {
    std::swap(edges[0], edges[1]);
  }
  for (const TopoDS_Edge& edge : edges) {
    if (fillet.Contour(edge) == 0) {
      fillet.Add(radius, edge);
    }
  }
  std::printf("%s, %.4f to %.4f rad, radius %.4f of %.4f: contours %d and %d\n", joint.name(), joint.angle_at(0.0),
              joint.angle_at(kBeyond), radius, joint.largest_radius(), fillet.Contour(joint.crease),
              fillet.Contour(joint.joined));
  std::fflush(stdout);
  CHECK(fillet.Contour(joint.crease) == 1);
  CHECK(fillet.Contour(joint.joined) == (vanishes ? 0 : 1));

  const TopoDS_Shape made   = port::built(fillet, "fillet");
  const bool         valid  = port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
  const double       change = valid ? std::abs(port::volume_of(made) - port::volume_of(joint.body)) : 0.0;
  const double       wanted = joint.expected(radius);
  std::printf("  valid %d, %.8f mm3 of %.8f\n", valid ? 1 : 0, change, wanted);
  if (vanishes) {
    CHECK(valid);
    CHECK(port::count_of(made, TopAbs_FACE) == port::count_of(joint.body, TopAbs_FACE) + (joint.cylindrical ? 2 : 1));
    CHECK(cylinders_of(made, radius) == (joint.cylindrical ? 1 : 0));
  }
  if (valid) {
    CHECK(std::abs(change - wanted) <= 0.05 * wanted);
  }
}

// The reason, on a valley and on a ridge, the contour begun from either edge.
void test_rounding_ends_in_a_point_where_the_faces_are_only_joined() {
  for (const Case& given : {rib(0.04), slope(0.04)}) {
    const Joint joint(given);
    check_rounded(joint, 1.0, true);
    check_rounded(joint, 1.0, true, First::Joined);
  }
}

// The contact just off the tube's face at the quarter points, and just on it.
void test_contact_just_off_the_face_and_just_on_it() {
  for (const Case& given : {rib(0.04), slope(0.04)}) {
    const Joint joint(given);
    check_rounded(joint, 0.97 * joint.largest_radius(), true);
    check_rounded(joint, 1.03 * joint.largest_radius(), false);
  }
}

// The faces just less than a tenth of a radian apart all along the joined edge.
void test_faces_just_within_a_tenth_of_a_radian() {
  for (const Case& given : {rib(0.098), slope(0.097)}) {
    const Joint joint(given);
    CHECK(std::max(joint.angle_at(0.0), joint.angle_at(kBeyond)) < 0.1);
    check_rounded(joint, 0.3, true);
  }
}

// Just more. The rib's joined edge is within the limit again from a quarter of
// its length on, only its end at P is not: left out there, it had no end.
void test_faces_just_beyond_a_tenth_of_a_radian() {
  const Joint valley(rib(0.102)), ridge(slope(0.103));
  CHECK(valley.angle_at(0.0) > 0.1 && valley.angle_at(0.25 * kBeyond) < 0.1);
  CHECK(ridge.angle_at(0.0) > 0.1 && ridge.angle_at(kBeyond) > 0.1);
  check_rounded(valley, 0.3, false);
  check_rounded(ridge, 0.3, false);
}

// A rounding that is a cylinder, between two planes and along a tube, on a valley
// and on a ridge.
void test_cylinder_ends_in_a_point_where_the_faces_are_only_joined() {
  for (const Case& given : {plane_up(0.04), plane_up(0.02), plane_down(0.04), rib_along(0.04), slope_along(0.04)}) {
    const Joint joint(given);
    check_rounded(joint, 1.0, true);
    check_rounded(joint, 0.3, true);
  }
}

} // namespace

MITCAD_PORT_TEST("5696", test_rounding_ends_in_a_point_where_the_faces_are_only_joined);
MITCAD_PORT_TEST("5696", test_cylinder_ends_in_a_point_where_the_faces_are_only_joined);
MITCAD_PORT_TEST("5696", test_contact_just_off_the_face_and_just_on_it);
MITCAD_PORT_TEST("5696", test_faces_just_within_a_tenth_of_a_radian);
MITCAD_PORT_TEST("5696", test_faces_just_beyond_a_tenth_of_a_radian);
