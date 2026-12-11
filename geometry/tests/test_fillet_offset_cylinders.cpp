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
// The layouts: the picture's (two circles of 20, 24 apart: the lower top
// ends in points at 74 degrees), one whose lower top ends at 105 degrees
// (mitcad#3974) and a B-spline outline. A rounding too large
// for the upper extrusion's height builds or fails in words, never that the
// result is not a closed solid. The kernel's own result is printed first, for the log.

#include <cmath>
#include <cstdio>
#include <optional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <Standard_ErrorHandler.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_State.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <TCollection_AsciiString.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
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

// For the log only (a case the fix does not cover yet): whether a dressup
// built a closed solid, and how much it added.
void print_outcome(const Case& c, const char* what, const ShapePtr& made) {
  if (!made) {
    return;
  }
  std::printf("  %s, %s: built, closed solid %d, added %.6f\n", c.name, what, closed_solid(made->occt()) ? 1 : 0,
              volume_of(made->occt()) - volume_of(c.body->occt()));
}

// The rounding and the chamfer of one case, the input untouched; with
// `checked` false their outcomes are printed only.
void round_and_bevel(const Case& c, double fillet_expected, double chamfer_expected, double band,
                     bool checked = true) {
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
  if (checked) {
    check_built(c, rounded, "F3:fillet(", fillet_expected, band);
  } else {
    print_outcome(c, "fillet", rounded);
  }
  ShapePtr bevelled;
  try {
    bevelled = chamfer("F3", *c.body, {bevel(c, kDistance)});
  } catch (const std::exception& failure) {
    std::printf("  %s, chamfer: %s\n", c.name, failure.what());
  }
  if (checked) {
    check_built(c, bevelled, "F3:chamfer(", chamfer_expected, band);
  } else {
    print_outcome(c, "chamfer", bevelled);
  }
  // (The input is not modified.)
  CHECK_NEAR_TOL(volume_of(c.body->occt()), before, 1e-12);
  CHECK(count_of(c.body->occt(), TopAbs_FACE) == faces_before);
}

// The arc of the circle of `upper`, `offset` from the lower axis: the
// rounding's and bevel's sections swept round the upper axis along the
// arc's angle (Pappus), within 10 % (the ends are cut by the lower
// cylinder, not by planes through the axis).
void circle_layout(const char* name, double upper, double offset, bool checked = true) {
  const Case c = circles(name, upper, offset);
  const double angle = arc_angle(upper, offset);
  const double fillet_expected = kRadius * kRadius * kCorner * (upper + kRadius * kCornerCentre) * angle;
  const double chamfer_expected = 0.5 * kDistance * kDistance * (upper + kDistance / 3.0) * angle;
  round_and_bevel(c, fillet_expected, chamfer_expected, 0.1, checked);
}

// The geometry kernel's own rounding of the picture's arc, printed.
void test_kernel_alone() {
  const Case c = circles("picture's layout", 20.0, 24.0);
  if (!c.body || c.edge < 0) {
    return;
  }
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(c.body->occt()).Shape();
  const TopoDS_Edge edge = TopoDS::Edge(c.body->edge(c.edge));
  TopoDS_Edge on_copy;
  for (TopExp_Explorer ex(copy, TopAbs_EDGE); ex.More() && on_copy.IsNull(); ex.Next()) {
    const BRepAdaptor_Curve a(TopoDS::Edge(ex.Current()));
    const BRepAdaptor_Curve b(edge);
    if (a.Value(0.5 * (a.FirstParameter() + a.LastParameter()))
            .Distance(b.Value(0.5 * (b.FirstParameter() + b.LastParameter()))) < 1e-7) {
      on_copy = TopoDS::Edge(ex.Current());
    }
  }
  CHECK(!on_copy.IsNull());
  if (on_copy.IsNull()) {
    return;
  }
  BRepFilletAPI_MakeFillet maker(copy);
  maker.Add(kRadius, on_copy);
  try {
    OCC_CATCH_SIGNALS
    maker.Build();
  } catch (const Standard_Failure& failure) {
    std::printf("  kernel: threw %s\n", failure.what());
    return;
  }
  if (!maker.IsDone()) {
    std::printf("  kernel: failed, %d faulty contours\n", maker.NbFaultyContours());
    return;
  }
  std::printf("  kernel: built, closed solid %d\n", closed_solid(maker.Shape()) ? 1 : 0);
}

void print_vertex_faces(const char* name, const char* what, const TopoDS_Shape& body, const TopoDS_Edge& edge);

// For the log: at each end of a case's edge, the faces and edges there;
// then the geometry kernel's own rounding and bevel of the edge on the body
// with the material outside the lower cylinder taken off within a box of
// 1.5, 2.2 and 3 times the size round each end (as wall_end in dressup.cpp
// takes it), the faces of one surface joined.
void probe_notched(const Case& c) {
  if (!c.body || c.edge < 0) {
    return;
  }
  const Shape& input = *c.body;
  const TopoDS_Edge& edge = TopoDS::Edge(input.edge(c.edge));
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_at;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
  TopExp::MapShapesAndUniqueAncestors(input.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  TopExp::MapShapesAndUniqueAncestors(input.occt(), TopAbs_VERTEX, TopAbs_FACE, faces_at);
  std::vector<gp_Pnt> ends;
  for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
    const gp_Pnt p = BRep_Tool::Pnt(vertex);
    ends.push_back(p);
    std::string types;
    for (const TopoDS_Shape& face : faces_at.FindFromKey(vertex)) {
      types += " " + std::to_string(static_cast<int>(BRepAdaptor_Surface(TopoDS::Face(face)).GetType()));
    }
    std::printf("  probe %s: end (%.4f, %.4f, %.4f): %d edges, faces of types%s\n", c.name, p.X(), p.Y(), p.Z(),
                edges_at.FindFromKey(vertex).Extent(), types.c_str());
  }
  const BRepAdaptor_Curve curve(edge);
  const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
  for (const double extent : {1.5, 2.2, 3.0}) {
    for (const bool round : {true, false}) {
      const double size = round ? kRadius : kDistance;
      const double s = extent * size;
      TopoDS_Shape body = input.occt();
      for (const gp_Pnt& p : ends) {
        const TopoDS_Shape box =
            BRepPrimAPI_MakeBox(gp_Pnt(p.X() - s, p.Y() - s, p.Z() - s), gp_Pnt(p.X() + s, p.Y() + s, p.Z() + s))
                .Shape();
        BRepAlgoAPI_Cut past(box, lower_rod());
        BRepAlgoAPI_Cut cut(body, past.Shape());
        if (!past.IsDone() || !cut.IsDone()) {
          std::printf("  probe %s %g: the cut fails\n", c.name, extent);
          body.Nullify();
          break;
        }
        body = cut.Shape();
      }
      if (body.IsNull()) {
        continue;
      }
      ShapeUpgrade_UnifySameDomain unify(body, true, true, false);
      unify.Build();
      body = unify.Shape();
      TopoDS_Edge picked;
      for (TopExp_Explorer ex(body, TopAbs_EDGE); ex.More() && picked.IsNull(); ex.Next()) {
        const BRepAdaptor_Curve other(TopoDS::Edge(ex.Current()));
        if (other.Value(0.5 * (other.FirstParameter() + other.LastParameter())).Distance(middle) < 1e-6) {
          picked = TopoDS::Edge(ex.Current());
        }
      }
      if (picked.IsNull()) {
        std::printf("  probe %s %g: the edge is not found on the notched body\n", c.name, extent);
        continue;
      }
      if (extent == 1.5) {
        print_vertex_faces(c.name, round ? "notched fillet" : "notched chamfer", body, picked);
      }
      NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> notched_edges;
      TopExp::MapShapesAndUniqueAncestors(body, TopAbs_VERTEX, TopAbs_EDGE, notched_edges);
      const int at_first = notched_edges.FindFromKey(TopExp::FirstVertex(picked)).Extent();
      const int at_last = notched_edges.FindFromKey(TopExp::LastVertex(picked)).Extent();
      std::string result;
      try {
        OCC_CATCH_SIGNALS
        if (round) {
          BRepFilletAPI_MakeFillet maker(body);
          maker.Add(size, picked);
          maker.Build();
          result = maker.IsDone() ? std::string("built, closed solid ") + (closed_solid(maker.Shape()) ? "1" : "0")
                                  : "failed, faulty contours " + std::to_string(maker.NbFaultyContours());
        } else {
          BRepFilletAPI_MakeChamfer maker(body);
          maker.Add(size, picked);
          maker.Build();
          result = maker.IsDone() ? std::string("built, closed solid ") + (closed_solid(maker.Shape()) ? "1" : "0")
                                  : "failed";
        }
      } catch (const Standard_Failure& failure) {
        result = std::string("threw ") + failure.what();
      }
      std::printf("  probe %s %g %s: notched body valid %d, %d and %d edges at the ends: %s\n", c.name, extent,
                  round ? "fillet" : "chamfer", BRepCheck_Analyzer(body).IsValid() ? 1 : 0, at_first, at_last,
                  result.c_str());
    }
  }
}

// For the log: at both ends of `edge` on `body`, each face there (its
// surface type, a cylinder's radius and axis' distance from the lower axis)
// and each edge there (its curve type and whether it bounds the face).
void print_vertex_faces(const char* name, const char* what, const TopoDS_Shape& body, const TopoDS_Edge& edge) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_at;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
  TopExp::MapShapesAndUniqueAncestors(body, TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  TopExp::MapShapesAndUniqueAncestors(body, TopAbs_VERTEX, TopAbs_FACE, faces_at);
  for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
    if (!faces_at.Contains(vertex) || !edges_at.Contains(vertex)) {
      continue;
    }
    const gp_Pnt p = BRep_Tool::Pnt(vertex);
    std::string faces;
    int k = 0;
    for (const TopoDS_Shape& face : faces_at.FindFromKey(vertex)) {
      const BRepAdaptor_Surface surface(TopoDS::Face(face), false);
      char text[160];
      if (surface.GetType() == GeomAbs_Cylinder) {
        std::snprintf(text, sizeof text, " f%d cylinder r %.6f axis off %.6f, %d edges;", k,
                      surface.Cylinder().Radius(), gp_Lin(surface.Cylinder().Axis()).Distance(gp::Origin()),
                      count_of(face, TopAbs_EDGE));
      } else {
        std::snprintf(text, sizeof text, " f%d type %d, %d edges;", k, static_cast<int>(surface.GetType()),
                      count_of(face, TopAbs_EDGE));
      }
      faces += text;
      ++k;
    }
    std::string edges;
    for (const TopoDS_Shape& other : edges_at.FindFromKey(vertex)) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(other));
      std::string on;
      int f = 0;
      for (const TopoDS_Shape& face : faces_at.FindFromKey(vertex)) {
        for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
          if (ex.Current().IsSame(other)) {
            on += " f" + std::to_string(f);
            break;
          }
        }
        ++f;
      }
      edges += " [type " + std::to_string(static_cast<int>(curve.GetType())) + (other.IsSame(edge) ? " picked" : "") +
               ", on" + on + ", tolerance " + std::to_string(BRep_Tool::Tolerance(TopoDS::Edge(other))) + "]";
    }
    std::printf("  route %s %s: vertex (%.4f, %.4f, %.4f) tolerance %.3g: faces%s edges%s\n", name, what, p.X(), p.Y(),
                p.Z(), BRep_Tool::Tolerance(vertex), faces.c_str(), edges.c_str());
  }
}

// For the log: the geometry kernel's rounding or bevel of `edge` on `body`:
// plain, with contours carried across notches, and as MitCad's rounding sets
// it up (contours stopped at turns, carried across notches; then also with
// its tight tolerances); each with the first failed corner's message.
void kernel_variants(const char* name, const char* what, const TopoDS_Shape& body, const TopoDS_Edge& edge, bool round,
                     double size) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  selected.Add(edge);
  for (int variant = 0; variant < (round ? 4 : 2); ++variant) {
    std::string result;
    try {
      OCC_CATCH_SIGNALS
      if (round) {
        BRepFilletAPI_MakeFillet maker(body);
        if (variant == 3) {
          maker.SetParams(1.0e-3, 1.0e-7, 1.0e-9, 1.0e-6, 1.0e-8, 1.0e-5);
        }
        if (variant >= 2) {
          maker.StopChainsAtTurns(selected);
        }
        maker.Add(size, edge);
        const int carried = variant >= 1 ? maker.CarryChainsAcrossNotches() : 0;
        maker.Build();
        if (maker.IsDone()) {
          result = "built, closed solid " + std::string(closed_solid(maker.Shape()) ? "1" : "0");
        } else {
          result = "failed, faulty contours " + std::to_string(maker.NbFaultyContours()) + ", faulty vertices " +
                   std::to_string(maker.NbFaultyVertices());
          if (maker.NbFaultyVertices() > 0) {
            result += ", corner kind " + std::to_string(static_cast<int>(maker.FailedCorner(1))) + ": " +
                      maker.FailedCornerMessage(1).ToCString();
          }
        }
        result = "carried " + std::to_string(carried) + ", " + result;
      } else {
        BRepFilletAPI_MakeChamfer maker(body);
        if (variant == 1) {
          maker.StopChainsAtTurns(selected);
        }
        maker.Add(size, edge);
        maker.Build();
        if (maker.IsDone()) {
          result = "built, closed solid " + std::string(closed_solid(maker.Shape()) ? "1" : "0");
        } else {
          result = "failed, faulty vertices " + std::to_string(maker.NbFaultyVertices());
          if (maker.NbFaultyVertices() > 0) {
            result += ", corner kind " + std::to_string(static_cast<int>(maker.FailedCorner(1))) + ": " +
                      maker.FailedCornerMessage(1).ToCString();
          }
        }
      }
    } catch (const Standard_Failure& failure) {
      result = std::string("threw ") + failure.what();
    }
    static const char* const kVariants[] = {"plain", "carried", "stopped at turns and carried", "tight"};
    static const char* const kChamferVariants[] = {"plain", "stopped at turns"};
    std::printf("  route %s %s: kernel %s: %s\n", name, what, round ? kVariants[variant] : kChamferVariants[variant],
                result.c_str());
  }
}

// For the log: the body as wall_end's route clears it (the regions past the
// lower cylinder within 1.5 times the size round both ends fused, cut off
// with MitCad's boolean, which joins the faces of one surface), then on it
// the geometry kernel's own rounding (without and with its contours carried
// across notches, as MitCad's rounding asks) or bevel, and MitCad's own
// Fillet or Chamfer: which of the two fails where the route fails.
void probe_route(const Case& c) {
  if (!c.body || c.edge < 0) {
    return;
  }
  const Shape& input = *c.body;
  const TopoDS_Edge& edge = TopoDS::Edge(input.edge(c.edge));
  const BRepAdaptor_Curve curve(edge);
  const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
  // (The lower side's own cylinder, as wall_end takes it.)
  const TopoDS_Face side = face_through(input.occt(), gp_Pnt(-kLower, 0.0, 0.5 * kTop));
  if (side.IsNull() || BRepAdaptor_Surface(side, false).GetType() != GeomAbs_Cylinder) {
    std::printf("  route %s: the lower side is not found\n", c.name);
    return;
  }
  const gp_Ax3 frame = BRepAdaptor_Surface(side, false).Cylinder().Position();
  const gp_Ax1 axis = frame.Axis();
  std::printf("  route %s: the lower side's axis through (%.6f, %.6f, %.6f) along (%.6f, %.6f, %.6f), frame %s\n",
              c.name, axis.Location().X(), axis.Location().Y(), axis.Location().Z(), axis.Direction().X(),
              axis.Direction().Y(), axis.Direction().Z(), frame.Direct() ? "right-handed" : "left-handed");
  // (The rod's axis as wall_end takes it: the right-handed frame with the
  // side's X and Y, so that the rod goes round as the side does.)
  const gp_Dir along_rod = frame.Direct() ? frame.Direction() : frame.Direction().Reversed();
  // (Cut with the lower rod as probe_notched cuts it, then as wall_end does.)
  for (int k = 0; k < 4; ++k) {
    const bool as_route = k >= 2;
    const bool round = k % 2 == 0;
    const std::string label = std::string(round ? "fillet" : "chamfer") + (as_route ? " as the route" : "");
    const char* what = label.c_str();
    const double size = round ? kRadius : kDistance;
    // (wall_end's reach: the extent times the contact, 10 tolerances more.)
    const double s = 1.5 * size + (as_route ? 1.0e-5 : 0.0);
    TopoDS_Shape tool;
    for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
      const gp_Pnt p = BRep_Tool::Pnt(vertex);
      const TopoDS_Shape box =
          BRepPrimAPI_MakeBox(gp_Pnt(p.X() - s, p.Y() - s, p.Z() - s), gp_Pnt(p.X() + s, p.Y() + s, p.Z() + s))
              .Shape();
      // (As wall_end: the wall's cylinder 4 reaches long about its own axis,
      // from 2 reaches before the end's foot on it, on the side's frame.)
      const double along = gp_Vec(axis.Location(), p).Dot(gp_Vec(along_rod));
      const gp_Pnt base = axis.Location().Translated(gp_Vec(along_rod) * (along - 2.0 * s));
      const TopoDS_Shape rod =
          as_route ? BRepPrimAPI_MakeCylinder(gp_Ax2(base, along_rod, frame.XDirection()), kLower, 4.0 * s).Shape()
                   : lower_rod();
      BRepAlgoAPI_Cut past(box, rod);
      if (!past.IsDone()) {
        tool.Nullify();
        break;
      }
      if (tool.IsNull()) {
        tool = past.Shape();
      } else {
        BRepAlgoAPI_Fuse both(tool, past.Shape());
        tool = both.IsDone() ? both.Shape() : TopoDS_Shape();
      }
    }
    if (tool.IsNull()) {
      std::printf("  route %s %s: the regions past the ends fail\n", c.name, what);
      continue;
    }
    const Shape cutter(tool);
    const BooleanResult cleared = boolean(BooleanOp::Cut, {&input}, cutter);
    if (cleared.pieces.size() != 1) {
      std::printf("  route %s %s: %d pieces\n", c.name, what, static_cast<int>(cleared.pieces.size()));
      continue;
    }
    const Shape& body = *cleared.pieces.front().shape;
    int picked = -1;
    for (int e = 0; e < body.edge_count() && picked < 0; ++e) {
      const BRepAdaptor_Curve other(TopoDS::Edge(body.edge(e)));
      if (other.Value(0.5 * (other.FirstParameter() + other.LastParameter())).Distance(middle) < 1e-6) {
        picked = e;
      }
    }
    if (picked < 0) {
      std::printf("  route %s %s: the edge is not found\n", c.name, what);
      continue;
    }
    const TopoDS_Edge& on_body = TopoDS::Edge(body.edge(picked));
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_at;
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_FACE, faces_at);
    std::string ends;
    for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(on_body), TopExp::LastVertex(on_body)}) {
      ends += " " + std::to_string(edges_at.FindFromKey(vertex).Extent()) + " edges, " +
              std::to_string(faces_at.FindFromKey(vertex).Extent()) + " faces;";
    }
    std::printf("  route %s %s: body valid %d, %d faces, at the ends%s\n", c.name, what,
                BRepCheck_Analyzer(body.occt()).IsValid() ? 1 : 0, body.face_count(), ends.c_str());
    print_vertex_faces(c.name, what, body.occt(), on_body);
    // (The kernel on the route's body, plain and set up as MitCad's
    // rounding sets it up; then on that body with the faces of one surface
    // joined again by the kernel's own unification, as probe_notched's.)
    kernel_variants(c.name, what, body.occt(), on_body, round, size);
    ShapeUpgrade_UnifySameDomain unify(body.occt(), true, true, false);
    unify.Build();
    const TopoDS_Shape unified = unify.Shape();
    TopoDS_Edge on_unified;
    for (TopExp_Explorer ex(unified, TopAbs_EDGE); ex.More() && on_unified.IsNull(); ex.Next()) {
      const BRepAdaptor_Curve other(TopoDS::Edge(ex.Current()));
      if (other.Value(0.5 * (other.FirstParameter() + other.LastParameter())).Distance(middle) < 1e-6) {
        on_unified = TopoDS::Edge(ex.Current());
      }
    }
    if (on_unified.IsNull()) {
      std::printf("  route %s %s unified: the edge is not found\n", c.name, what);
    } else {
      const std::string unified_label = std::string(what) + " unified";
      std::printf("  route %s %s: %d faces\n", c.name, unified_label.c_str(), count_of(unified, TopAbs_FACE));
      print_vertex_faces(c.name, unified_label.c_str(), unified, on_unified);
      kernel_variants(c.name, unified_label.c_str(), unified, on_unified, round, size);
    }
    try {
      ShapePtr made;
      if (round) {
        FilletSet set;
        set.size = FilletSize::Constant;
        set.radius = size;
        set.tangent_chain = true;
        set.edges.push_back(body.edge_name(picked));
        made = fillet("F3", body, {set}, true);
      } else {
        ChamferSet set;
        set.spec.type = ChamferType::EqualDistance;
        set.spec.distance = size;
        set.tangent_chain = true;
        set.edges.push_back(body.edge_name(picked));
        made = chamfer("F3", body, {set});
      }
      // (Built at the exact size, the rounding adds about its section swept
      // along the arc; a smaller retry adds less.)
      std::printf("  route %s %s: MitCad: %s, added %.6f, notes: %s\n", c.name, what,
                  !made ? "nothing" : (closed_solid(made->occt()) ? "built, closed solid 1" : "built, closed solid 0"),
                  made ? volume_of(made->occt()) - volume_of(body.occt()) : 0.0,
                  made ? notes(*made).c_str() : "");
    } catch (const std::exception& failure) {
      std::printf("  route %s %s: MitCad: %s\n", c.name, what, failure.what());
    }
  }
}

void test_probe_notched() {
  probe_notched(circles("picture's layout", 20.0, 24.0));
  probe_notched(circles("obtuse ends", 15.0, 28.0));
  probe_notched(spline_case());
  probe_route(circles("obtuse ends", 15.0, 28.0));
  probe_route(spline_case());
}

// The picture's layout: two circles of 20, 24 apart.
void test_picture_layout() {
  circle_layout("picture's layout", 20.0, 24.0);
}

// The lower top ending in points at an obtuse angle: circles of 20 and 15,
// 28 apart (mitcad#3974). The rounding's contact on the lower top meets the
// lower rim past the edge's end (at 135.0 degrees about the upper axis, the
// end at 136.5; in the picture's layout at 128.7, the end at 126.9): the
// rounding runs on a little past the end before it meets the wall. The
// lower side's axis points downwards; the wall's region is cut with a
// cylinder going round it as the side does, so that the side is one face
// again at both ends of the arc (probe_route's "as the route").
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

// A rounding higher than the upper extrusion (12 against 10) and a chamfer
// as wide: built as one valid closed solid, or a failure that says why in
// words, never that the result is not a closed solid.
void test_too_large_in_words() {
  const Case c = circles("picture's layout", 20.0, 24.0);
  if (!c.body || c.edge < 0) {
    return;
  }
  try {
    const ShapePtr made = fillet("F3", *c.body, {rounding(c, 12.0)}, true);
    CHECK(made != nullptr);
    if (made) {
      std::printf("fillet 12: built, notes: %s\n", notes(*made).c_str());
      CHECK(closed_solid(made->occt()));
    }
  } catch (const std::exception& failure) {
    const std::string shown = failure.what();
    std::printf("fillet 12: %s\n", shown.c_str());
    CHECK(shown.find("not a closed solid") == std::string::npos);
  }
  try {
    const ShapePtr made = chamfer("F3", *c.body, {bevel(c, 12.0)});
    CHECK(made != nullptr);
    if (made) {
      std::printf("chamfer 12: built, notes: %s\n", notes(*made).c_str());
      CHECK(closed_solid(made->occt()));
    }
  } catch (const std::exception& failure) {
    const std::string shown = failure.what();
    std::printf("chamfer 12: %s\n", shown.c_str());
    CHECK(shown.find("not a closed solid") == std::string::npos);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_offset_cylinders) {
  // (Unbuffered: the lines in order with the dressup's traces on the
  // standard error, MITCAD_TRACE_END_PLANES.)
  std::setvbuf(stdout, nullptr, _IONBF, 0);
  test::guarded("test_kernel_alone", test::test_kernel_alone);
  test::guarded("test_probe_notched", test::test_probe_notched);
  test::guarded("test_picture_layout", test::test_picture_layout);
  test::guarded("test_obtuse_ends", test::test_obtuse_ends);
  test::guarded("test_spline_edge", test::test_spline_edge);
  test::guarded("test_too_large_in_words", test::test_too_large_in_words);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
