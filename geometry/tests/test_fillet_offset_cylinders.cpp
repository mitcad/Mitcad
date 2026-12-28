// SPDX-License-Identifier: MIT
// A curved concave edge rounded and chamfered where it ends on a lower
// extrusion's rim (GitHub mitcad/Mitcad#1356, mitcad#3941), rebuilt from the
// report's picture: a round extrusion 10 high (F1, its axis the z axis) and
// on its top a second extrusion 10 high (F2), offset so that it overhangs
// the lower one's rim. The edge where the upper one's side meets the lower
// one's top (an arc of the upper circle, or of a closed B-spline outline)
// ends at two vertices on the lower one's rim, where the lower one's side
// and the overhang's underside meet too: four faces at each end. The
// geometry kernel's own rounding leaves the body open there at every size;
// the dressup ends on the lower one's side, that side grown up past the rim
// to meet it (wall_end in dressup.cpp), as the report's hand-drawn result
// shows.
//
// Each case must build one valid closed solid that keeps all of the input,
// adds material only inside the lower one's cylinder (nothing hangs past
// the rim), ends at both vertices on a face of the lower one's cylinder,
// and adds about the rounding's or bevel's cross-section along the edge.
// The layouts: two circles whose lower top ends in points at 105 degrees
// (mitcad#3974) and a B-spline outline.

#include <cmath>
#include <cstdio>
#include <optional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <Standard_ErrorHandler.hxx>
#include <TopAbs_State.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TCollection_AsciiString.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTop = 10.0;    // the lower extrusion's top, z
constexpr double kHeight = 10.0; // the upper extrusion's height
constexpr double kLower = 20.0;  // the lower extrusion's radius
constexpr double kRadius = 2.0;  // the rounding's radius
constexpr double kDistance = 1.5; // the chamfer's distance

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
    ++n;
  }
  return n;
}

// One solid, every shell of it closed, valid.
bool closed_solid(const TopoDS_Shape& shape) {
  if (count_of(shape, TopAbs_SOLID) != 1 || !BRepCheck_Analyzer(shape).IsValid()) {
    return false;
  }
  int shells = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SHELL); ex.More(); ex.Next()) {
    ++shells;
    if (!BRep_Tool::IsClosed(ex.Current())) {
      return false;
    }
  }
  return shells > 0;
}

std::string notes(const Shape& shape) {
  std::string text;
  for (const std::string& note : shape.notes()) {
    text += (text.empty() ? "" : "; ") + note;
  }
  return text;
}

ShapePtr extruded(const std::string& feature, Region region, double base, double height) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(0.0, 0.0, base);
  spec.regions = {std::move(region)};
  spec.start = 0.0;
  spec.end = height;
  return extrude(spec);
}

Region named_circle(double cx, double radius, const std::string& segment) {
  Region region = circle_region(cx, 0.0, radius);
  region.loops[0].segments[0].name = segment;
  region.name = "r{" + segment + "}";
  return region;
}

// A closed C2 cubic spline outline about (24, 0), symmetric about the x
// axis, through points 16 to 19 from that centre; its point nearest the
// lower extrusion's axis at (7, 0), inside the lower circle, its points at
// 90 and 270 degrees outside it.
Region spline_outline() {
  const double radii[8] = {18.0, 16.0, 17.0, 19.0, 17.0, 19.0, 17.0, 16.0};
  std::vector<gp_Pnt2d> points;
  for (int i = 0; i < 8; ++i) {
    const double angle = kPi / 4.0 * i;
    points.emplace_back(24.0 + radii[i] * std::cos(angle), radii[i] * std::sin(angle));
  }
  occ::handle<NCollection_HArray1<gp_Pnt2d>> through = new NCollection_HArray1<gp_Pnt2d>(1, 8);
  // (A periodic interpolation takes one parameter more than points: the
  // closing chord's end.)
  occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, 9);
  double length = 0.0;
  for (int i = 0; i < 8; ++i) {
    through->SetValue(i + 1, points[static_cast<std::size_t>(i)]);
    if (i > 0) {
      length += points[static_cast<std::size_t>(i)].Distance(points[static_cast<std::size_t>(i - 1)]);
    }
    at->SetValue(i + 1, length);
  }
  at->SetValue(9, length + points[7].Distance(points[0]));
  Geom2dAPI_Interpolate interpolate(through, at, true, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const occ::handle<Geom2d_BSplineCurve> curve = interpolate.Curve();
  Segment spline;
  spline.name = "c2";
  spline.kind = SegmentKind::BSpline;
  spline.degree = curve->Degree();
  spline.periodic = curve->IsPeriodic();
  for (int i = 1; i <= curve->NbPoles(); ++i) {
    spline.poles.push_back(curve->Pole(i));
  }
  for (int i = 1; i <= curve->NbKnots(); ++i) {
    spline.knots.push_back(curve->Knot(i));
    spline.multiplicities.push_back(curve->Multiplicity(i));
  }
  spline.start = spline.end = curve->Value(curve->FirstParameter());
  Region region;
  region.name = "r{c2}";
  region.loops.push_back(Loop{{spline}});
  return region;
}

// The lower extrusion (F1, radius 20 about the z axis, z 0 to 10) and the
// upper one (F2, `upper`, z 10 to 20), joined.
ShapePtr stacked(const Region& upper) {
  const ShapePtr lower = extruded("F1", named_circle(0.0, kLower, "c1"), 0.0, kTop);
  const ShapePtr top = extruded("F2", upper, kTop, kHeight);
  const BooleanResult joined = boolean(BooleanOp::Join, {lower.get()}, *top);
  CHECK(joined.pieces.size() == 1);
  return joined.pieces.empty() ? nullptr : joined.pieces.front().shape;
}

// A case: its name, the body and the picked edge.
struct Case {
  const char* name = "";
  ShapePtr body;
  int edge = -1;
};

// The edge of `body` on the lower top's plane whose middle is nearest
// `middle` (within 1), or -1.
int edge_near(const Shape& body, const gp_Pnt& middle) {
  int found = -1;
  double best = 1.0;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt m = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(m.Z() - kTop) < 1e-7 && m.Distance(middle) < best) {
      best = m.Distance(middle);
      found = e;
    }
  }
  return found;
}

Case circles(const char* name, double upper, double offset) {
  Case c;
  c.name = name;
  c.body = stacked(named_circle(offset, upper, "c2"));
  if (c.body) {
    c.edge = edge_near(*c.body, gp_Pnt(offset - upper, 0.0, kTop));
    CHECK(c.edge >= 0);
  }
  return c;
}

Case spline_case() {
  Case c;
  c.name = "B-spline outline";
  c.body = stacked(spline_outline());
  if (c.body) {
    c.edge = edge_near(*c.body, gp_Pnt(7.0, 0.0, kTop));
    CHECK(c.edge >= 0);
  }
  return c;
}

// The angle the arc of the circle of `upper` `offset` from the lower axis
// spans inside the lower circle.
double arc_angle(double upper, double offset) {
  const double x = (offset * offset + kLower * kLower - upper * upper) / (2.0 * offset);
  const double y = std::sqrt(kLower * kLower - x * x);
  return 2.0 * std::atan2(y, offset - x);
}

// The lower extrusion's cylinder, solid, over the whole body's height.
TopoDS_Shape lower_rod() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -1.0), gp::DZ()), kLower, kTop + kHeight + 2.0).Shape();
}

double cut_volume(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut cut(a, b);
  CHECK(cut.IsDone());
  return cut.IsDone() ? std::abs(volume_of(cut.Shape())) : 1.0e9;
}

// The face of `shape` that `point` lies on (within 1e-6), or null.
TopoDS_Face face_through(const TopoDS_Shape& shape, const gp_Pnt& point) {
  const TopoDS_Shape vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    BRepExtrema_DistShapeShape distance(vertex, ex.Current());
    if (distance.IsDone() && distance.Value() < 1e-6) {
      return TopoDS::Face(ex.Current());
    }
  }
  return TopoDS_Face();
}

// The point on the lower cylinder 0.15 above its rim and 0.15 along it from
// the edge's end `end`, on the side of the lower top (where the input has
// no material just inside the cylinder): inside the end of the rounding or
// bevel, on the face it ends on.
std::optional<gp_Pnt> beside_end(const Shape& input, const gp_Pnt& end) {
  const double angle = std::atan2(end.Y(), end.X());
  std::optional<gp_Pnt> found;
  for (const double sign : {1.0, -1.0}) {
    const double a = angle + sign * 0.15 / kLower;
    const gp_Pnt inside((kLower - 0.05) * std::cos(a), (kLower - 0.05) * std::sin(a), kTop + 0.15);
    BRepClass3d_SolidClassifier classifier(input.occt(), inside, 1e-7);
    if (classifier.State() == TopAbs_OUT) {
      if (found) {
        return std::nullopt;
      }
      found = gp_Pnt(kLower * std::cos(a), kLower * std::sin(a), kTop + 0.15);
    }
  }
  return found;
}

// The checks of one built case: one valid closed solid holding all of the
// input, the material added only inside the lower cylinder, about
// `expected` of it (within `band`), its new faces named `made_prefix`,
// and at both ends of the edge a face of the lower cylinder.
void check_built(const Case& c, const ShapePtr& made, const std::string& made_prefix, double expected, double band) {
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const Shape& input = *c.body;
  const double added = volume_of(made->occt()) - volume_of(input.occt());
  std::printf("  %s: built, %d faces, added %.6f (about %.6f), notes: %s\n", c.name, count_of(made->occt(), TopAbs_FACE),
              added, expected, notes(*made).c_str());
  CHECK(closed_solid(made->occt()));
  CHECK_NEAR_TOL(added, expected, band);
  // (Nothing of the input taken away; nothing added past the rim.)
  CHECK(cut_volume(input.occt(), made->occt()) < 1e-6);
  BRepAlgoAPI_Cut more(made->occt(), input.occt());
  CHECK(more.IsDone());
  if (more.IsDone()) {
    const double past = cut_volume(more.Shape(), lower_rod());
    std::printf("  %s: added past the rim %.9f\n", c.name, past);
    CHECK(past < 1e-6);
  }
  int faces = 0;
  for (int f = 0; f < made->face_count(); ++f) {
    for (const std::string& name : made->face_names(f)) {
      if (name.rfind(made_prefix, 0) == 0) {
        ++faces;
        break;
      }
    }
  }
  CHECK(faces >= 1);
  // Both ends on the lower cylinder, grown up past the rim.
  const TopoDS_Edge& edge = TopoDS::Edge(input.edge(c.edge));
  for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
    const gp_Pnt end = BRep_Tool::Pnt(vertex);
    CHECK(std::abs(std::hypot(end.X(), end.Y()) - kLower) < 1e-5);
    const std::optional<gp_Pnt> beside = beside_end(input, end);
    CHECK(beside.has_value());
    if (!beside) {
      continue;
    }
    // (No face of the input there: the rim is lower.)
    CHECK(face_through(input.occt(), *beside).IsNull());
    const TopoDS_Face face = face_through(made->occt(), *beside);
    CHECK(!face.IsNull());
    if (face.IsNull()) {
      continue;
    }
    const BRepAdaptor_Surface surface(face, false);
    CHECK(surface.GetType() == GeomAbs_Cylinder);
    if (surface.GetType() == GeomAbs_Cylinder) {
      const gp_Cylinder cylinder = surface.Cylinder();
      CHECK(std::abs(cylinder.Radius() - kLower) < 1e-6);
      CHECK(cylinder.Axis().Direction().IsParallel(gp::DZ(), 1e-9));
      CHECK(gp_Lin(cylinder.Axis()).Distance(gp::Origin()) < 1e-6);
    }
  }
}

// The rounding's corner section, over r^2, and its centre's distance from
// the face it stands on, over r (a square less a quarter disc).
const double kCorner = 1.0 - kPi / 4.0;
const double kCornerCentre = (10.0 - 3.0 * kPi) / (12.0 - 3.0 * kPi);

FilletSet rounding(const Case& c, double radius) {
  FilletSet set;
  set.size = FilletSize::Constant;
  set.radius = radius;
  set.tangent_chain = true;
  set.edges.push_back(c.body->edge_name(c.edge));
  return set;
}

ChamferSet bevel(const Case& c, double distance) {
  ChamferSet set;
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = distance;
  set.tangent_chain = true;
  set.edges.push_back(c.body->edge_name(c.edge));
  return set;
}

// The rounding and the chamfer of one case, the input untouched.
void round_and_bevel(const Case& c, double fillet_expected, double chamfer_expected, double band) {
  if (!c.body || c.edge < 0) {
    return;
  }
  const double before = volume_of(c.body->occt());
  const int faces_before = count_of(c.body->occt(), TopAbs_FACE);
  ShapePtr rounded;
  try {
    rounded = fillet("F3", *c.body, {rounding(c, kRadius)}, true);
  } catch (const std::exception& failure) {
    std::printf("  %s, fillet: %s\n", c.name, failure.what());
  }
  check_built(c, rounded, "F3:fillet(", fillet_expected, band);
  ShapePtr bevelled;
  try {
    bevelled = chamfer("F3", *c.body, {bevel(c, kDistance)});
  } catch (const std::exception& failure) {
    std::printf("  %s, chamfer: %s\n", c.name, failure.what());
  }
  check_built(c, bevelled, "F3:chamfer(", chamfer_expected, band);
  // (The input is not modified.)
  CHECK_NEAR_TOL(volume_of(c.body->occt()), before, 1e-12);
  CHECK(count_of(c.body->occt(), TopAbs_FACE) == faces_before);
}

// The arc of the circle of `upper`, `offset` from the lower axis: the
// rounding's and bevel's sections swept round the upper axis along the
// arc's angle (Pappus), within 10 % (the ends are cut by the lower
// cylinder, not by planes through the axis).
void circle_layout(const char* name, double upper, double offset) {
  const Case c = circles(name, upper, offset);
  const double angle = arc_angle(upper, offset);
  const double fillet_expected = kRadius * kRadius * kCorner * (upper + kRadius * kCornerCentre) * angle;
  const double chamfer_expected = 0.5 * kDistance * kDistance * (upper + kDistance / 3.0) * angle;
  round_and_bevel(c, fillet_expected, chamfer_expected, 0.1);
}

// The lower top ending in points at an obtuse angle: circles of 20 and 15,
// 28 apart (mitcad#3974). The rounding's contact on the lower top meets the
// lower rim past the edge's end (at 135.0 degrees about the upper axis, the
// end at 136.5; in the picture's layout, two circles of 20, 24 apart, at
// 128.7, the end at 126.9): the rounding runs on a little past the end before
// it meets the wall. The lower side's axis points downwards; the wall's region
// is cut with a cylinder going round it as the side does, so that the side is
// one face again at both ends of the arc.
void test_obtuse_ends() {
  circle_layout("obtuse ends", 15.0, 28.0);
}

// The upper outline a closed B-spline: the sections along the edge's
// length, within 25 % (the edge bends, its curvature changing).
void test_spline_edge() {
  const Case c = spline_case();
  if (!c.body || c.edge < 0) {
    return;
  }
  const BRepAdaptor_Curve curve(TopoDS::Edge(c.body->edge(c.edge)));
  CHECK(curve.GetType() == GeomAbs_BSplineCurve);
  const double length = GCPnts_AbscissaPoint::Length(curve);
  round_and_bevel(c, kRadius * kRadius * kCorner * length, 0.5 * kDistance * kDistance * length, 0.25);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_offset_cylinders) {
  // (Unbuffered: the lines in order with the dressup's traces on the
  // standard error, MITCAD_TRACE_END_PLANES.)
  std::setvbuf(stdout, nullptr, _IONBF, 0);
  test::guarded("test_obtuse_ends", test::test_obtuse_ends);
  test::guarded("test_spline_edge", test::test_spline_edge);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
