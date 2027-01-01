// SPDX-License-Identifier: MIT
// The concave arc between two stacked round extrusions made from one sketch
// whose outlines cross (GitHub mitcad/Mitcad#1990, mitcad#6955). The sketch
// lies on the plane between the two; its outlines cross at two points and
// bound three regions, the lens inside both and a crescent on each side. The
// lower extrusion (F1) goes down from the lens and the left crescent, the
// upper one (F2) up from the lens and the right one, so that it overhangs the
// lower one's rim. The picked arc, where the upper side meets the lower top,
// ends at the two crossing points.
//
// Each side is swept from its outline's two pieces, which meet at the
// crossing points: the merge of a cylinder's pieces puts the side's seam on
// one of the lines between them, so that it ends at an end of the arc, where
// four faces meet already (test_seam_at_the_arcs_end checks that it does); a
// free-form side stays in two pieces that meet smoothly there. The bodies of
// geometry.fillet_stacked_cylinders, from whole circles each, have neither.
//
// Each size must build one valid closed solid that keeps all of the input,
// adds material only inside the lower cylinder, ends at both ends of the arc
// on the lower side, and adds exactly the section swept round the upper axis
// within the lower cylinder (along the free-form outline: within 3 %).
//
// What a dressup adds along the free-form outline is measured as a body of
// its own, not as the difference of the two whole bodies: BRepGProp takes
// one Gauss rule round a whole side extruded from a B-spline (it asks only
// B-spline surfaces for their knots) and measures about the mean of the
// body's vertices, so that the error round the outer side changes with the
// vertices a dressup adds: by 18 mm3 here, where 2 mm add 30.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <optional>
#include <string>
#include <utility>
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
#include <GProp_GProps.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_State.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTop = 10.0;    // the sketch's plane: the lower one's top
constexpr double kHeight = 10.0; // the upper one's height

// Two circles of one radius, the upper one's centre on the x axis.
struct Layout {
  const char* name;
  double radius;
  double offset;
};

// (The report's circles of 30, the upper one through the lower one's centre
// as its pictures show; their offset is not given.)
constexpr Layout kReported{"reported", 15.0, 15.0};

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

bool closed_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
    ++solids;
  }
  int shells = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SHELL); ex.More(); ex.Next()) {
    ++shells;
    if (!BRep_Tool::IsClosed(ex.Current())) {
      return false;
    }
  }
  return solids == 1 && shells > 0 && BRepCheck_Analyzer(shape).IsValid();
}

Segment arc(const std::string& name, double cx, double radius, double from, double to) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Arc;
  segment.center = gp_Pnt2d(cx, 0.0);
  segment.radius = radius;
  segment.start_angle = from;
  segment.end_angle = to;
  return segment;
}

Region region(const std::string& name, std::vector<Segment> segments) {
  Region made;
  made.name = "r{" + name + "}";
  made.loops.push_back(Loop{std::move(segments)});
  return made;
}

// The sketch's three regions.
struct Regions {
  Region lens;
  Region left;
  Region right;
};

// The regions of two crossing circles, c1 about the origin and c2 about
// (offset, 0): a circle's pieces named as the sketch names them.
Regions of_circles(const Layout& l) {
  const double half = std::acos(0.5 * l.offset / l.radius);
  const Segment c1_out = arc("c1[c2,c2]#0", 0.0, l.radius, half, 2.0 * kPi - half);
  const Segment c1_in = arc("c1[c2,c2]#1", 0.0, l.radius, -half, half);
  const Segment c2_in = arc("c2[c1,c1]#0", l.offset, l.radius, kPi - half, kPi + half);
  const Segment c2_out = arc("c2[c1,c1]#1", l.offset, l.radius, kPi + half, 3.0 * kPi - half);
  return {region("lens", {c1_in, c2_in}), region("left", {c1_out, c2_in}), region("right", {c2_out, c1_in})};
}

// The same regions drawn as six arcs: each circle also cut at its point
// farthest from the other one.
Regions of_arcs(const Layout& l) {
  const double half = std::acos(0.5 * l.offset / l.radius);
  const Segment c1 = arc("c1[c2,c3]", 0.0, l.radius, half, kPi);
  const Segment c2 = arc("c2[c1,c3]", 0.0, l.radius, kPi, 2.0 * kPi - half);
  const Segment c3 = arc("c3[c2,c1]", 0.0, l.radius, -half, half);
  const Segment c4 = arc("c4[c6,c5]", l.offset, l.radius, kPi - half, kPi + half);
  const Segment c5 = arc("c5[c4,c6]", l.offset, l.radius, kPi + half, 2.0 * kPi);
  const Segment c6 = arc("c6[c5,c4]", l.offset, l.radius, 0.0, kPi - half);
  return {region("lens", {c3, c4}), region("left", {c1, c2, c4}), region("right", {c5, c6, c3})};
}

ShapePtr extruded(const std::string& feature, const Region& a, const Region& b, bool up, double height) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(0.0, 0.0, kTop);
  spec.regions = {a, b};
  spec.direction = up ? gp_Dir(0.0, 0.0, 1.0) : gp_Dir(0.0, 0.0, -1.0);
  spec.start = 0.0;
  spec.end = height;
  return extrude(spec);
}

// The body, the lower cylinder's radius and the picked edge.
struct Body {
  std::string name;
  double radius = 0.0;
  ShapePtr shape;
  int edge = -1;
};

// The two extrusions joined; the picked edge the one on the sketch's plane
// whose middle is nearest `middle`.
Body stacked(const std::string& name, double radius, const Regions& regions, const gp_Pnt& middle) {
  Body body;
  body.name = name;
  body.radius = radius;
  const ShapePtr lower = extruded("F1", regions.lens, regions.left, false, kTop);
  const ShapePtr upper = extruded("F2", regions.lens, regions.right, true, kHeight);
  const BooleanResult joined = boolean(BooleanOp::Join, {lower.get()}, *upper);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return body;
  }
  body.shape = joined.pieces.front().shape;
  CHECK(closed_solid(body.shape->occt()));
  double best = 1.0;
  for (int e = 0; e < body.shape->edge_count(); ++e) {
    const TopoDS_Edge& edge = body.shape->edge(e);
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt m = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(m.Z() - kTop) < 1e-7 && m.Distance(middle) < best) {
      best = m.Distance(middle);
      body.edge = e;
    }
  }
  CHECK(body.edge >= 0);
  std::printf("%s: %d faces, %d edges\n", body.name.c_str(), body.shape->face_count(), body.shape->edge_count());
  return body;
}

Body stacked(const Layout& l, bool circles) {
  return stacked(std::string(l.name) + (circles ? " circles" : " arcs"), l.radius,
                 circles ? of_circles(l) : of_arcs(l), gp_Pnt(l.offset - l.radius, 0.0, kTop));
}

// How many seams end at the picked edge's ends.
int seams_at_ends(const Body& body) {
  int seams = 0;
  const TopoDS_Edge& picked = body.shape->edge(body.edge);
  for (int e = 0; e < body.shape->edge_count(); ++e) {
    const TopoDS_Edge& edge = body.shape->edge(e);
    bool seam = false;
    for (int f = 0; f < body.shape->face_count() && !seam; ++f) {
      const TopoDS_Face& face = body.shape->face(f);
      int uses = 0;
      for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
        uses += ex.Current().IsSame(edge) ? 1 : 0;
      }
      seam = uses == 2;
    }
    if (!seam) {
      continue;
    }
    for (const TopoDS_Vertex& end : {TopExp::FirstVertex(picked), TopExp::LastVertex(picked)}) {
      if (end.IsSame(TopExp::FirstVertex(edge)) || end.IsSame(TopExp::LastVertex(edge))) {
        ++seams;
      }
    }
  }
  return seams;
}

// The angle the circle of `rho` about the upper axis spans inside the lower
// circle.
double span(const Layout& l, double rho) {
  const double c = (rho * rho + l.offset * l.offset - l.radius * l.radius) / (2.0 * rho * l.offset);
  return 2.0 * std::acos(std::max(-1.0, std::min(1.0, c)));
}

template <class F>
double integral(F&& f, double a, double b) {
  const int n = 4000;
  const double h = (b - a) / n;
  double sum = f(a) + f(b);
  for (int i = 1; i < n; ++i) {
    sum += f(a + h * i) * (i % 2 == 1 ? 4.0 : 2.0);
  }
  return sum * h / 3.0;
}

// The material a rounding of `r` and a bevel of `d` add: the section swept
// round the upper axis within the lower cylinder (as
// geometry.fillet_stacked_cylinders works them out). A ball larger than the
// upper one is high does not touch its side: it rolls on the upper top's rim,
// its centre r above the lower top and `reach` outside the rim, as round a
// whole boss (port patch 8286). A bevel is cut off at the upper top.
double rounding_volume(const Layout& l, double r) {
  const double past = std::max(0.0, r - kHeight);
  const double reach = std::sqrt(r * r - past * past);
  return integral(
      [&l, r, reach](double t) {
        const double rho = l.radius + reach - r * std::cos(t);
        return (r - r * std::sin(t)) * rho * span(l, rho) * r * std::sin(t);
      },
      std::asin(past / r), kPi / 2.0);
}

double bevel_volume(const Layout& l, double d) {
  return integral([&l, d](double rho) { return std::min(l.radius + d - rho, kHeight) * rho * span(l, rho); }, l.radius,
                  l.radius + d);
}

// `a` less `b`, both left as they are; null where it fails.
TopoDS_Shape untouched_cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut cut;
  NCollection_List<TopoDS_Shape> arguments;
  NCollection_List<TopoDS_Shape> tools;
  arguments.Append(a);
  tools.Append(b);
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.SetNonDestructive(true);
  cut.Build();
  CHECK(cut.IsDone() && !cut.HasErrors());
  return cut.IsDone() && !cut.HasErrors() ? cut.Shape() : TopoDS_Shape();
}

// The point on the lower cylinder beside the arc's end, over the lower top,
// where the end of a rounding or bevel of `size` lies on it: a little along
// the rim from the end, a fifth of the size above it. (On the side where
// the input has no material just inside the cylinder.)
std::optional<gp_Pnt> beside_end(const Body& body, const gp_Pnt& end, double size) {
  const double angle = std::atan2(end.Y(), end.X());
  std::optional<gp_Pnt> found;
  for (const double sign : {1.0, -1.0}) {
    const double a = angle + sign * 0.1155 * size / body.radius;
    const double inside = body.radius - 0.01 * size;
    const double z = kTop + 0.2 * size;
    BRepClass3d_SolidClassifier classifier(body.shape->occt(),
                                           gp_Pnt(inside * std::cos(a), inside * std::sin(a), z), 1e-7);
    if (classifier.State() == TopAbs_OUT) {
      if (found) {
        return std::nullopt;
      }
      found = gp_Pnt(body.radius * std::cos(a), body.radius * std::sin(a), z);
    }
  }
  return found;
}

// How many points of a grid over the two extrusions (8 a side, off its
// symmetry) inside the input lie outside `made`: none where the result keeps
// all of the input, found without a boolean (the input less the result is a
// weak case for the kernel, see geometry.fillet_stacked_cylinders).
int input_points_outside(const Body& body, const TopoDS_Shape& made) {
  BRepClass3d_SolidClassifier in_input(body.shape->occt());
  BRepClass3d_SolidClassifier in_made(made);
  constexpr int kSide = 8;
  int inside = 0;
  int outside = 0;
  for (int i = 0; i < kSide; ++i) {
    for (int j = 0; j < kSide; ++j) {
      for (int k = 0; k < kSide; ++k) {
        // (x to 2.2 radii: the upper outline ends at 42, the lower radius 20.)
        const gp_Pnt p(body.radius * (3.2 * (i + 0.37) / kSide - 1.0), body.radius * (2.0 * (j + 0.41) / kSide - 1.0),
                       (kTop + kHeight) * (k + 0.43) / kSide);
        in_input.Perform(p, 1e-7);
        if (in_input.State() != TopAbs_IN) {
          continue;
        }
        ++inside;
        in_made.Perform(p, 1e-7);
        if (in_made.State() != TopAbs_IN && in_made.State() != TopAbs_ON) {
          std::printf("    a point of the input outside the result: (%.4f %.4f %.4f)\n", p.X(), p.Y(), p.Z());
          ++outside;
        }
      }
    }
  }
  CHECK(inside > 100);
  return outside;
}

// The checks of one built size: `expected` added within `relative` of it.
// With `free_form` (an outline that is no circle) what is added is measured
// as a body of its own.
void check_built(const Body& body, const char* what, double size, const ShapePtr& made, double expected,
                 double relative, bool free_form = false) {
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const Shape& input = *body.shape;
  const double apart = volume_of(made->occt()) - volume_of(input.occt());
  const TopoDS_Shape more = untouched_cut(made->occt(), input.occt());
  const double added = free_form && !more.IsNull() ? std::abs(volume_of(more)) : apart;
  std::printf("  %s %s %g: built, %d faces, added %.6f (expected %.6f)\n", body.name.c_str(), what, size,
              made->face_count(), added, expected);
  CHECK(closed_solid(made->occt()));
  CHECK_NEAR_TOL(added, expected, relative);
  // (Nothing of the input taken away: what the result has more is all that
  // was added, or, on a free-form outline, no point of a grid inside the
  // input lies outside the result. Nothing added past the lower cylinder.)
  CHECK(!more.IsNull());
  if (free_form) {
    std::printf("  %s %s %g: the bodies' volumes %.6f apart\n", body.name.c_str(), what, size, apart);
    CHECK(input_points_outside(body, made->occt()) == 0);
  }
  if (!more.IsNull()) {
    if (!free_form) {
      CHECK(std::abs(std::abs(volume_of(more)) - added) < 1e-4);
    }
    const TopoDS_Shape rod =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -1.0), gp::DZ()), body.radius, kTop + kHeight + 2.0).Shape();
    const TopoDS_Shape past = untouched_cut(more, rod);
    CHECK(!past.IsNull() && std::abs(volume_of(past)) < 1e-5);
  }
  // Its face named after the picked edge as the input names it.
  const std::string name = std::string("F3:") + what + "(" + input.edge_name(body.edge) + ")";
  bool named = false;
  for (int f = 0; f < made->face_count(); ++f) {
    for (const std::string& held : made->face_names(f)) {
      named = named || held.rfind(name, 0) == 0;
    }
  }
  CHECK(named);
  // At both ends on the lower side, grown up past the rim.
  const TopoDS_Edge& edge = input.edge(body.edge);
  for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
    const std::optional<gp_Pnt> beside = beside_end(body, BRep_Tool::Pnt(vertex), size);
    CHECK(beside.has_value());
    if (!beside) {
      continue;
    }
    const TopoDS_Shape point = BRepBuilderAPI_MakeVertex(*beside).Vertex();
    bool on_lower_side = false;
    for (int f = 0; f < made->face_count() && !on_lower_side; ++f) {
      const BRepAdaptor_Surface surface(made->face(f), false);
      if (surface.GetType() != GeomAbs_Cylinder || std::abs(surface.Cylinder().Radius() - body.radius) > 1e-6 ||
          gp_Lin(surface.Cylinder().Axis()).Distance(gp::Origin()) > 1e-6) {
        continue;
      }
      BRepExtrema_DistShapeShape distance(point, made->face(f));
      on_lower_side = distance.IsDone() && distance.Value() < 1e-6;
    }
    CHECK(on_lower_side);
  }
}

ShapePtr rounded(const Body& body, double radius) {
  FilletSet set;
  set.size = FilletSize::Constant;
  set.radius = radius;
  set.tangent_chain = true;
  set.edges.push_back(body.shape->edge_name(body.edge));
  return fillet("F3", *body.shape, {set}, true);
}

ShapePtr bevelled(const Body& body, double distance) {
  ChamferSet set;
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = distance;
  set.tangent_chain = true;
  set.edges.push_back(body.shape->edge_name(body.edge));
  return chamfer("F3", *body.shape, {set});
}

// One size built, null where it fails, the failure printed.
template <class Dress>
ShapePtr dressed(const Body& body, const char* what, double size, Dress&& dress) {
  std::printf("  %s %s %g\n", body.name.c_str(), what, size);
  std::fflush(stdout);
  try {
    return dress(body, size);
  } catch (const std::exception& failure) {
    std::printf("  %s %s %g: %s\n", body.name.c_str(), what, size, failure.what());
    return nullptr;
  }
}

void sizes(const Layout& l, const Body& body, const std::vector<double>& radii, const std::vector<double>& distances) {
  if (!body.shape || body.edge < 0) {
    return;
  }
  const double before = volume_of(body.shape->occt());
  for (const double r : radii) {
    const double expected = rounding_volume(l, r);
    check_built(body, "fillet", r, dressed(body, "fillet", r, rounded), expected, 1e-4);
  }
  for (const double d : distances) {
    const double expected = bevel_volume(l, d);
    check_built(body, "chamfer", d, dressed(body, "chamfer", d, bevelled), expected, 1e-4);
  }
  // (The input as it was.)
  CHECK_NEAR_TOL(volume_of(body.shape->occt()), before, 1e-9);
}

// What the circles' body has that one from whole circles has not: a seam
// that ends where the picked arc does.
void test_seam_at_the_arcs_end() {
  const Body circles = stacked(kReported, true);
  const Body arcs = stacked(kReported, false);
  if (!circles.shape || circles.edge < 0 || !arcs.shape || arcs.edge < 0) {
    return;
  }
  std::printf("seams at the arc's ends: circles %d, arcs %d\n", seams_at_ends(circles), seams_at_ends(arcs));
  CHECK(seams_at_ends(circles) > 0);
  CHECK_NEAR_TOL(volume_of(circles.shape->occt()), volume_of(arcs.shape->occt()), 1e-6);
}

// The report's body from circles: its 7 mm, and from 0.5 up to the upper
// one's height; 12, higher than that, rolls on the upper top's rim.
void test_circles() {
  sizes(kReported, stacked(kReported, true), {0.5, 3.0, 7.0, 10.0, 12.0}, {2.0, 7.0, 10.0});
}

// A piece of a B-spline from parameter `a` to `b` as a sketch segment.
Segment spline_piece(const std::string& name, const occ::handle<Geom2d_BSplineCurve>& whole, double a, double b) {
  const occ::handle<Geom2d_BSplineCurve> curve = occ::down_cast<Geom2d_BSplineCurve>(whole->Copy());
  curve->Segment(a, b);
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::BSpline;
  segment.degree = curve->Degree();
  segment.periodic = curve->IsPeriodic();
  for (int i = 1; i <= curve->NbPoles(); ++i) {
    segment.poles.push_back(curve->Pole(i));
  }
  for (int i = 1; i <= curve->NbKnots(); ++i) {
    segment.knots.push_back(curve->Knot(i));
    segment.multiplicities.push_back(curve->Multiplicity(i));
  }
  segment.start = curve->Value(curve->FirstParameter());
  segment.end = curve->Value(curve->LastParameter());
  return segment;
}

// What a section `height` high at each distance up to `size` from a closed
// outline (run anticlockwise) adds outside it, within the circle of `lower`
// about the origin.
template <class Height>
double along_outline(const occ::handle<Geom2d_BSplineCurve>& outline, double lower, double size, Height&& height) {
  const int along = 8000;
  const int across = 100;
  const double first = outline->FirstParameter();
  const double step = (outline->LastParameter() - first) / along;
  const double width = size / across;
  double sum = 0.0;
  for (int i = 0; i < along; ++i) {
    gp_Pnt2d p;
    gp_Vec2d d1;
    gp_Vec2d d2;
    outline->D2(first + (i + 0.5) * step, p, d1, d2);
    const double speed = d1.Magnitude();
    const double curvature = d1.Crossed(d2) / (speed * speed * speed);
    const gp_Vec2d outward(d1.Y() / speed, -d1.X() / speed);
    for (int k = 0; k < across; ++k) {
      const double s = (k + 0.5) * width;
      if (p.Translated(outward * s).Distance(gp_Pnt2d(0.0, 0.0)) < lower) {
        sum += height(s) * (1.0 + curvature * s) * speed * step * width;
      }
    }
  }
  return sum;
}

// A circle of 20 and the closed B-spline outline of
// geometry.fillet_offset_cylinders about (24, 0), crossing it: the spline
// cut in two where they cross, its side two faces that meet smoothly on the
// lines up from the arc's ends.
void test_spline_in_pieces() {
  constexpr double kLower = 20.0;
  const double radii[8] = {18.0, 16.0, 17.0, 19.0, 17.0, 19.0, 17.0, 16.0};
  const occ::handle<NCollection_HArray1<gp_Pnt2d>> through = new NCollection_HArray1<gp_Pnt2d>(1, 8);
  const occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, 9);
  double length = 0.0;
  for (int i = 0; i < 8; ++i) {
    const double angle = kPi / 4.0 * i;
    through->SetValue(i + 1, gp_Pnt2d(24.0 + radii[i] * std::cos(angle), radii[i] * std::sin(angle)));
    length += i > 0 ? through->Value(i + 1).Distance(through->Value(i)) : 0.0;
    at->SetValue(i + 1, length);
  }
  at->SetValue(9, length + through->Value(8).Distance(through->Value(1)));
  Geom2dAPI_Interpolate interpolate(through, at, true, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  if (!interpolate.IsDone()) {
    return;
  }
  const occ::handle<Geom2d_BSplineCurve> outline = interpolate.Curve();
  // (It enters the circle between its third and fourth points and leaves it
  // between its sixth and seventh.)
  const auto crossing = [&](double outside, double inside) {
    for (int i = 0; i < 100; ++i) {
      const double middle = 0.5 * (outside + inside);
      (outline->Value(middle).Distance(gp_Pnt2d(0.0, 0.0)) > kLower ? outside : inside) = middle;
    }
    return 0.5 * (outside + inside);
  };
  const double enters = crossing(at->Value(3), at->Value(4));
  const double leaves = crossing(at->Value(7), at->Value(6));
  const gp_Pnt2d top = outline->Value(enters);
  const gp_Pnt2d bottom = outline->Value(leaves);
  CHECK(top.Y() > 0.0 && bottom.Y() < 0.0);
  const double from = std::atan2(bottom.Y(), bottom.X());
  const double to = std::atan2(top.Y(), top.X());
  const Segment c1_out = arc("c1[c2,c2]#0", 0.0, kLower, to, 2.0 * kPi + from);
  const Segment c1_in = arc("c1[c2,c2]#1", 0.0, kLower, from, to);
  const Segment c2_in = spline_piece("c2[c1,c1]#0", outline, enters, leaves);
  const Segment c2_out = spline_piece("c2[c1,c1]#1", outline, leaves, enters + at->Value(9));
  const Regions regions{region("lens", {c1_in, c2_in}), region("left", {c1_out, c2_in}),
                        region("right", {c2_out, c1_in})};
  const gp_Pnt2d middle = outline->Value(0.5 * (enters + leaves));
  const Body body = stacked("B-spline outline in pieces", kLower, regions, gp_Pnt(middle.X(), middle.Y(), kTop));
  if (!body.shape || body.edge < 0) {
    return;
  }
  std::printf("seams at the arc's ends: %d\n", seams_at_ends(body));
  // (About 30.1 and 39.6 mm3.)
  const double fill =
      along_outline(outline, kLower, 2.0, [](double s) { return 2.0 - std::sqrt(4.0 - (2.0 - s) * (2.0 - s)); });
  check_built(body, "fillet", 2.0, dressed(body, "fillet", 2.0, rounded), fill, 0.03, true);
  const double cut = along_outline(outline, kLower, 1.5, [](double s) { return 1.5 - s; });
  check_built(body, "chamfer", 1.5, dressed(body, "chamfer", 1.5, bevelled), cut, 0.03, true);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_crossing_outlines) {
  // (Unbuffered: the lines in order with the trace on the standard error.)
  std::setvbuf(stdout, nullptr, _IONBF, 0);
  test::guarded("test_seam_at_the_arcs_end", test::test_seam_at_the_arcs_end);
  test::guarded("test_circles", test::test_circles);
  test::guarded("test_spline_in_pieces", test::test_spline_in_pieces);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
