// SPDX-License-Identifier: MIT
// The concave arc between two stacked offset cylinders rounded and chamfered
// at sizes its faces allow (GitHub mitcad/Mitcad#1426, mitcad#4108): a round
// extrusion of 50 diameter, 20 high (F1, its axis the z axis), and on its top
// a second one alike (F2) centred on the lower one's rim, at (25, 0). The
// edge where the upper one's side meets the lower one's top is the upper
// circle's arc inside the lower circle (120 to 240 degrees about (25, 0)); it
// ends at (12.5, +-21.65, 20) on the lower one's rim, where the lower top (a
// crescent) ends in 60 degree points and the overhang's underside and the
// lower one's side meet too. Near those points the crescent is narrower than
// any rounding or bevel reaches along it, so each runs past the crescent's
// points onto the lower one's side, which grows up to meet it.
//
// Each size must build one valid closed solid that keeps all of the input,
// adds material only inside the lower one's cylinder, ends at both vertices
// on the lower one's side, and adds exactly the rounding's or bevel's section
// swept round the upper axis within the lower cylinder (integrated here). The
// sizes are some of those the report and the ticket tried: roundings of 0.5
// to 20 (the upper side's height), bevels of 2 to 20.
//
// The same pattern in a second body (mitcad#3941's: circles of 40 diameter,
// 24 apart, each 10 high, its crescent's points blunter) at sizes up to 8; at
// 8 the boxes round the two ends, taken larger, cut the overhang in two (the
// wall route then keeps the piece holding the edge and puts the other back).
//
// Larger than the upper side is high (21 against 20, 12 against the second
// body's 10) the ball does not touch that side: it rolls on the upper top's
// rim, and the rounding ends there (as round a whole boss, port patch 8286).
// The bevel of that size fails
// in words, never that the result is not a closed solid, no names or ids
// (a known failure: one that builds fails as an unexpected pass).

#include <algorithm>
#include <cmath>
#include <cstdio>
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
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The two bodies: both extrusions' radius, the upper one's centre on the x
// axis, the lower one's top (z), the upper one's height.
struct Layout {
  const char* name;
  double radius;
  double offset;
  double top;
  double height;
};

constexpr Layout kReported{"reported", 25.0, 25.0, 20.0, 20.0};
constexpr Layout kBlunter{"blunter", 20.0, 24.0, 10.0, 10.0};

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

Region named_circle(double cx, double radius, const std::string& segment) {
  Region region = circle_region(cx, 0.0, radius);
  region.loops[0].segments[0].name = segment;
  region.name = "r{" + segment + "}";
  return region;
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

// The body (F1 and F2 joined) and the picked edge: the edge on the lower
// top's plane through the arc's middle.
struct Body {
  Layout layout{};
  ShapePtr shape;
  int edge = -1;
};

Body stacked(const Layout& l) {
  Body body;
  body.layout = l;
  const ShapePtr lower = extruded("F1", named_circle(0.0, l.radius, "c1"), 0.0, l.top);
  const ShapePtr upper = extruded("F2", named_circle(l.offset, l.radius, "c2"), l.top, l.height);
  const BooleanResult joined = boolean(BooleanOp::Join, {lower.get()}, *upper);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return body;
  }
  body.shape = joined.pieces.front().shape;
  const gp_Pnt middle(l.offset - l.radius, 0.0, l.top);
  double best = 1.0e-3;
  for (int e = 0; e < body.shape->edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.shape->edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt m = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (m.Distance(middle) < best) {
      best = m.Distance(middle);
      body.edge = e;
    }
  }
  CHECK(body.edge >= 0);
  return body;
}

// The angle the circle of `rho` about the upper axis spans inside the lower
// circle (the part facing the lower axis).
double span(const Layout& l, double rho) {
  const double c = (rho * rho + l.offset * l.offset - l.radius * l.radius) / (2.0 * rho * l.offset);
  return 2.0 * std::acos(std::max(-1.0, std::min(1.0, c)));
}

// Simpson's rule of `f` over [a, b] in 4000 steps.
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

// The material a rounding of `r` adds: the section under the ball's arc,
// standing on the lower top against the upper side, swept round the upper
// axis, within the lower cylinder. A ball larger than the upper side is high
// does not touch that side: it rolls on the upper top's rim, its centre r
// above the lower top and `reach` outside the rim (r itself where it touches
// the side). Over the section's arc, t from the rim or the side to 90 degrees
// on the lower top: the distance from the upper axis rho = R + reach -
// r cos t, the height above the lower top r - r sin t, d rho = r sin t dt.
double rounding_volume(const Layout& l, double r) {
  const double past = std::max(0.0, r - l.height);
  const double reach = std::sqrt(r * r - past * past);
  return integral(
      [&l, r, reach](double t) {
        const double rho = l.radius + reach - r * std::cos(t);
        return (r - r * std::sin(t)) * rho * span(l, rho) * r * std::sin(t);
      },
      std::asin(past / r), kPi / 2.0);
}

// The material an equal-distance bevel of `d` adds: its section (a right
// triangle with legs of d on the upper side and on the lower top, cut off
// at the upper top) swept round the upper axis, within the lower cylinder.
double bevel_volume(const Layout& l, double d) {
  return integral([&l, d](double rho) { return std::min(l.radius + d - rho, l.height) * rho * span(l, rho); },
                  l.radius, l.radius + d);
}

// The lower cylinder, solid, over the whole body's height.
TopoDS_Shape lower_rod(const Layout& l) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -1.0), gp::DZ()), l.radius, l.top + l.height + 2.0).Shape();
}

// `a` less `b`, both left as they are (the result shares faces and edges
// with the input, which a destructive boolean may change in place); null
// where it fails.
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

double cut_volume(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  const TopoDS_Shape rest = untouched_cut(a, b);
  return rest.IsNull() ? 1.0e9 : std::abs(volume_of(rest));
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

// The point on the lower cylinder beside the edge's end `end`, on the
// crescent's side, where the rounding's or bevel's end of size `size` lies
// on it: about a tenth of the size off the upper side, a fifth of it above
// the lower top (inside both sections' ends there).
gp_Pnt on_lower_side(const Layout& l, const gp_Pnt& end, double size) {
  const double angle = std::atan2(end.Y(), end.X());
  const gp_Pnt centre(l.offset, 0.0, l.top);
  for (const double sign : {1.0, -1.0}) {
    // (Along the rim, 0.866 of each step away from the upper side.)
    const double a = angle + sign * 0.1 * size / 0.866 / l.radius;
    const gp_Pnt p(l.radius * std::cos(a), l.radius * std::sin(a), l.top + 0.2 * size);
    if (std::hypot(p.X() - centre.X(), p.Y() - centre.Y()) > l.radius) {
      return p;
    }
  }
  return end;
}

// How many points of a grid over the body's box (12 a side, off the
// grid's symmetry) inside the input lie outside `made`: none where the
// result keeps all of the input, found without a boolean.
int input_points_outside(const Body& body, const TopoDS_Shape& made) {
  const Layout& l = body.layout;
  const double x0 = -l.radius;
  const double x1 = l.offset + l.radius;
  const double z1 = l.top + l.height;
  BRepClass3d_SolidClassifier in_input(body.shape->occt());
  BRepClass3d_SolidClassifier in_made(made);
  constexpr int kSide = 12;
  int outside = 0;
  for (int i = 0; i < kSide; ++i) {
    for (int j = 0; j < kSide; ++j) {
      for (int k = 0; k < kSide; ++k) {
        const gp_Pnt p(x0 + (x1 - x0) * (i + 0.37) / kSide, l.radius * (2.0 * (j + 0.41) / kSide - 1.0),
                       z1 * (k + 0.43) / kSide);
        in_input.Perform(p, 1.0e-7);
        if (in_input.State() != TopAbs_IN) {
          continue;
        }
        in_made.Perform(p, 1.0e-7);
        if (in_made.State() != TopAbs_IN && in_made.State() != TopAbs_ON) {
          std::printf("    a point of the input outside the result: (%.4f %.4f %.4f)\n", p.X(), p.Y(), p.Z());
          ++outside;
        }
      }
    }
  }
  return outside;
}

std::string notes(const Shape& shape) {
  std::string text;
  for (const std::string& note : shape.notes()) {
    text += (text.empty() ? "" : "; ") + note;
  }
  return text;
}

// The checks of one size: one valid closed solid holding all of the input,
// the material added only inside the lower cylinder, `expected` of it, its
// new faces named `made_prefix`, at both ends of the edge the lower
// cylinder's side grown up to meet it.
void check_built(const Body& body, const char* what, double size, const ShapePtr& made, const std::string& made_prefix,
                 double expected) {
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const Layout& l = body.layout;
  const Shape& input = *body.shape;
  const double added = volume_of(made->occt()) - volume_of(input.occt());
  std::printf("  %s %s %g: built, %d faces, added %.6f (exactly %.6f), notes: %s\n", l.name, what, size,
              count_of(made->occt(), TopAbs_FACE), added, expected, notes(*made).c_str());
  CHECK(closed_solid(made->occt()));
  CHECK(std::abs(added - expected) <= 1.0e-4 * expected + 1.0e-6);
  // (Nothing of the input taken away: the result less the input is all the
  // volume added, so the input less the result, the difference of the two,
  // is empty. Measured this way round: the cut of the input by a result
  // whose faces all lie on or past the input's, sharing none of them, is
  // the kernel's weak case, mitcad#4108: at the blunter body's 8 it left
  // more than the whole input, though the result is valid and exact.
  // Nothing added past the rim.)
  const TopoDS_Shape more = untouched_cut(made->occt(), input.occt());
  CHECK(!more.IsNull());
  if (!more.IsNull()) {
    const double lost = std::abs(volume_of(more)) - added;
    std::printf("    the result less the input %.6f, the input less the result %.6f\n", std::abs(volume_of(more)), lost);
    CHECK(std::abs(lost) < 1e-4);
    CHECK(cut_volume(more, lower_rod(l)) < 1e-5);
  }
  CHECK(input_points_outside(body, made->occt()) == 0);
  bool named = false;
  for (int f = 0; f < made->face_count() && !named; ++f) {
    for (const std::string& name : made->face_names(f)) {
      named = named || name.rfind(made_prefix, 0) == 0;
    }
  }
  CHECK(named);
  const TopoDS_Edge& edge = TopoDS::Edge(input.edge(body.edge));
  for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
    const gp_Pnt end = BRep_Tool::Pnt(vertex);
    CHECK(std::abs(std::hypot(end.X(), end.Y()) - l.radius) < 1e-5);
    const gp_Pnt beside = on_lower_side(l, end, size);
    CHECK(beside.Distance(end) > 1e-9);
    // (No face of the input there: the rim is lower.)
    CHECK(face_through(input.occt(), beside).IsNull());
    const TopoDS_Face face = face_through(made->occt(), beside);
    CHECK(!face.IsNull());
    if (face.IsNull()) {
      continue;
    }
    const BRepAdaptor_Surface surface(face, false);
    CHECK(surface.GetType() == GeomAbs_Cylinder);
    if (surface.GetType() == GeomAbs_Cylinder) {
      const gp_Cylinder cylinder = surface.Cylinder();
      CHECK(std::abs(cylinder.Radius() - l.radius) < 1e-6);
      CHECK(cylinder.Axis().Direction().IsParallel(gp::DZ(), 1e-9));
      CHECK(gp_Lin(cylinder.Axis()).Distance(gp::Origin()) < 1e-6);
    }
  }
}

FilletSet rounding(const Body& body, double radius) {
  FilletSet set;
  set.size = FilletSize::Constant;
  set.radius = radius;
  set.tangent_chain = true;
  set.edges.push_back(body.shape->edge_name(body.edge));
  return set;
}

ChamferSet bevel(const Body& body, double distance) {
  ChamferSet set;
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = distance;
  set.tangent_chain = true;
  set.edges.push_back(body.shape->edge_name(body.edge));
  return set;
}

// The rounding of each of `sizes` on the layout's body, the input
// untouched.
void rounding_sizes(const Layout& l, const std::vector<double>& sizes) {
  const Body body = stacked(l);
  if (!body.shape || body.edge < 0) {
    return;
  }
  const double before = volume_of(body.shape->occt());
  for (const double r : sizes) {
    ShapePtr made;
    try {
      made = fillet("F3", *body.shape, {rounding(body, r)}, true);
    } catch (const std::exception& failure) {
      std::printf("  %s fillet %g: %s\n", l.name, r, failure.what());
    }
    // (The input as it was after the dressup, and after the checks.)
    CHECK_NEAR_TOL(volume_of(body.shape->occt()), before, 1e-12);
    check_built(body, "fillet", r, made, "F3:fillet(", rounding_volume(l, r));
    CHECK_NEAR_TOL(volume_of(body.shape->occt()), before, 1e-12);
    std::fflush(stdout);
  }
  CHECK_NEAR_TOL(volume_of(body.shape->occt()), before, 1e-12);
}

// The bevel of each of `sizes` on the layout's body, the input untouched.
void bevel_sizes(const Layout& l, const std::vector<double>& sizes) {
  const Body body = stacked(l);
  if (!body.shape || body.edge < 0) {
    return;
  }
  const double before = volume_of(body.shape->occt());
  for (const double d : sizes) {
    ShapePtr made;
    try {
      made = chamfer("F3", *body.shape, {bevel(body, d)});
    } catch (const std::exception& failure) {
      std::printf("  %s chamfer %g: %s\n", l.name, d, failure.what());
    }
    // (The input as it was after the dressup, and after the checks.)
    CHECK_NEAR_TOL(volume_of(body.shape->occt()), before, 1e-12);
    check_built(body, "chamfer", d, made, "F3:chamfer(", bevel_volume(l, d));
    CHECK_NEAR_TOL(volume_of(body.shape->occt()), before, 1e-12);
    std::fflush(stdout);
  }
  CHECK_NEAR_TOL(volume_of(body.shape->occt()), before, 1e-12);
}

// Sizes of the report and the ticket: the smallest, the largest and one or
// two between.
void test_rounding_sizes() {
  rounding_sizes(kReported, {0.5, 5.0, 13.0, 20.0});
}

void test_bevel_sizes() {
  bevel_sizes(kReported, {2.0, 15.3, 20.0});
}

// The second body with the same pattern.
void test_blunter_points() {
  rounding_sizes(kBlunter, {2.0, 8.0});
  bevel_sizes(kBlunter, {1.5, 8.0});
}

// A failure a person reads: the message before the places' line in words,
// no names, ids or coordinates, never that the result is not a closed
// solid; the places' line there.
void check_in_words(const std::string& text) {
  const std::size_t tail = text.find(kPlacedTail);
  const std::string message = text.substr(0, tail);
  std::printf("  refused: %s\n", message.c_str());
  CHECK(!message.empty());
  CHECK(message.find("not a closed solid") == std::string::npos);
  for (const char* id : {"E{", "F1", "F2", "F3", "r{", "(25", "(12.5"}) {
    CHECK(message.find(id) == std::string::npos);
  }
  CHECK(tail != std::string::npos);
}

// The bevel of `size` on the layout's body, a known failure: refused in
// words. A built one fails as an unexpected pass (its size then goes to
// bevel_sizes, which has the exact volume of a bevel cut off at the upper
// top).
void bevel_refused(const Layout& l, double size) {
  const Body body = stacked(l);
  if (!body.shape || body.edge < 0) {
    return;
  }
  ShapePtr made;
  try {
    made = chamfer("F3", *body.shape, {bevel(body, size)});
  } catch (const std::exception& failure) {
    check_in_words(failure.what());
    return;
  }
  std::printf("  unexpected pass: %s chamfer %g built, added %.6f (exactly %.6f)\n", l.name, size,
              made ? volume_of(made->occt()) - volume_of(body.shape->occt()) : 0.0, bevel_volume(l, size));
  CHECK(false);
}

// Larger than the upper side is high (21 against 20, and 12 against 10 on
// the blunter body): the ball rolls on the upper top's rim; the bevel is
// refused in words.
void test_past_the_upper_side() {
  rounding_sizes(kReported, {21.0});
  rounding_sizes(kBlunter, {12.0});
  bevel_refused(kReported, 21.0);
  bevel_refused(kBlunter, 12.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_stacked_cylinders) {
  test::guarded("test_rounding_sizes", test::test_rounding_sizes);
  test::guarded("test_bevel_sizes", test::test_bevel_sizes);
  test::guarded("test_blunter_points", test::test_blunter_points);
  test::guarded("test_past_the_upper_side", test::test_past_the_upper_side);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
