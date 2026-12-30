// SPDX-License-Identifier: MIT
// Port patch 7422 (mitcad#7422): a face on an offset surface, or on a surface of
// revolution or extrusion, is integrated along u between the knots of what the
// surface is made from, and until it settles.
//
// - The offset face lies 2 below a wavy B-spline sheet of degree 9 by 3 with 200
//   spans along v, like the inner wall of a shelled loft. Its area is compared
//   with a plain product rule of the test's own, over each span. Taken as one
//   span along u with 5 to 7 points, by the precision asked for, the area is
//   3 % too large, 1.2 % too small and 0.8 % too small.
// - A piece of that face has an S for its lower edge: the edge's middle lies at
//   the v of its two ends, with an arc to either side. A part of an edge that has
//   not settled counts for nothing once it is a strip of no width; its width is
//   how far it goes along v, not how far apart its ends are, or both arcs would
//   be left out (0.8 % of this piece).
// - The swept bodies hold what a formula over their profile says: a vase turned
//   about an axis 50 away from the point the volume is integrated about, and a
//   plate with a wavy outline of 40 spans.
// - The reported kind: a lofted bottle shelled 2 and 1 inside, from the body
//   stored beside the DRAW cases (skipped where that is not on the machine). Its
//   volume was a fifth less asked for 1e-9 than for 1e-6, and three times as much
//   asked for 1e-11 with the thinner wall. One of its small offset faces lies on a
//   fitted rounding that runs back on itself, where halving used to have no end.
//
// The limits the patch adds are derived in its header; each has a case just inside
// and one just outside it (mitcad#7841). The face there is swept from a straight
// line that is run along at a speed of the test's own (Paced): the speed is the
// area's integrand, so the case can be set to one side of a limit, and the line
// keeps the parameters it is asked for, which show how it was divided.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <functional>
#include <initializer_list>
#include <iterator>
#include <memory>
#include <set>
#include <string>
#include <system_error>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomEval_RepCurveDesc.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Geom2d_BezierCurve.hxx>
#include <NCollection_List.hxx>
#include <Standard_NotImplemented.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kAsked[] = {1e-6, 1e-9, 1e-11};

// The integral of `value` over [from, to] in `parts` equal parts of five Gauss
// points each.
template <typename Value>
double integral(const double from, const double to, const int parts, const Value& value) {
  constexpr double kNodes[] = {0.0, 0.5384693101056831, 0.9061798459386640};
  constexpr double kWeights[] = {0.5688888888888889, 0.4786286704993665, 0.2369268850561891};
  const double half = 0.5 * (to - from) / parts;
  double sum = 0.0;
  for (int part = 0; part < parts; ++part) {
    const double middle = from + (2 * part + 1) * half;
    sum += half * kWeights[0] * value(middle);
    for (int node = 1; node < 3; ++node) {
      sum += half * kWeights[node] * (value(middle - half * kNodes[node]) + value(middle + half * kNodes[node]));
    }
  }
  return sum;
}

// The clamped knots 0, 1, ... `spans` of a spline of `degree`.
void clamped_knots(const int spans, const int degree, NCollection_Array1<double>& knots,
                   NCollection_Array1<int>& mults) {
  mults.Init(1);
  mults(1) = degree + 1;
  mults(spans + 1) = degree + 1;
  for (int i = 0; i <= spans; ++i) {
    knots(i + 1) = i;
  }
}

constexpr int kSheetSpans = 200;

// The surface 2 below a wavy sheet of degree 9 by 3, one span along u and
// kSheetSpans along v.
occ::handle<Geom_OffsetSurface> offset_of_a_wavy_sheet() {
  constexpr int kDegreeU = 9;
  constexpr int kDegreeV = 3;
  NCollection_Array1<double> u_knots(1, 2);
  NCollection_Array1<int> u_mults(1, 2);
  clamped_knots(1, kDegreeU, u_knots, u_mults);
  NCollection_Array1<double> v_knots(1, kSheetSpans + 1);
  NCollection_Array1<int> v_mults(1, kSheetSpans + 1);
  clamped_knots(kSheetSpans, kDegreeV, v_knots, v_mults);
  NCollection_Array2<gp_Pnt> poles(1, kDegreeU + 1, 1, kSheetSpans + kDegreeV);
  for (int i = 0; i <= kDegreeU; ++i) {
    for (int j = 0; j < kSheetSpans + kDegreeV; ++j) {
      poles(i + 1, j + 1) =
          gp_Pnt(2.0 * j, 10.0 * i, 25.0 * std::cos(2.1 * i) + 0.8 * std::sin(0.7 * j + 0.3 * i));
    }
  }
  const occ::handle<Geom_BSplineSurface> sheet =
      new Geom_BSplineSurface(poles, u_knots, v_knots, u_mults, v_mults, kDegreeU, kDegreeV);
  return new Geom_OffsetSurface(sheet, -2.0);
}

// The area of the surface over a unit of u and v.
double area_density(const occ::handle<Geom_OffsetSurface>& surface, const double u, const double v) {
  gp_Pnt point;
  gp_Vec along_u, along_v;
  surface->D1(u, v, point, along_u, along_v);
  return along_u.Crossed(along_v).Magnitude();
}

void check_area(const TopoDS_Face& face, const double area) {
  for (const double asked : kAsked) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props, asked);
    const double off = std::abs(std::abs(props.Mass()) - area) / area;
    std::printf("  asked for %g: %.9f, %.3g off\n", asked, props.Mass(), off);
    CHECK(off <= 1e-6);
  }
}

void test_area_of_an_offset_face_of_many_spans() {
  const occ::handle<Geom_OffsetSurface> offset = offset_of_a_wavy_sheet();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(offset, 1e-7).Face();
  CHECK(port::valid(face));

  auto own_area = [&](const int parts_u, const int parts_v) {
    return integral(0.0, kSheetSpans, kSheetSpans * parts_v, [&](const double v) {
      return integral(0.0, 1.0, parts_u, [&](const double u) { return area_density(offset, u, v); });
    });
  };
  const double area = own_area(16, 2);
  const double rougher = own_area(12, 1);
  std::printf("  the offset face by the test's own rule: %.9f, a rougher one %.9f\n", area, rougher);
  CHECK(std::abs(rougher - area) <= 1e-8 * area);

  check_area(face, area);
}

// An edge on the surface along the Bezier curve through (u, v) poles.
TopoDS_Edge edge_on(const occ::handle<Geom_OffsetSurface>& surface, const std::initializer_list<gp_Pnt2d> poles) {
  NCollection_Array1<gp_Pnt2d> array(1, static_cast<int>(poles.size()));
  int i = 0;
  for (const gp_Pnt2d& pole : poles) {
    array(++i) = pole;
  }
  const occ::handle<Geom2d_BezierCurve> curve = new Geom2d_BezierCurve(array);
  return BRepBuilderAPI_MakeEdge(curve, surface, 0.0, 1.0).Edge();
}

void test_area_beside_an_edge_that_turns_back() {
  // The lower edge goes from (0, 100.5) to (1, 100.5): with u = t its v is
  // 100.5 + 4.5 t (1 - t) (1 - 2 t), 100.5 again in the middle.
  constexpr double kLow = 100.5;
  constexpr double kSwing = 1.5;
  constexpr double kHigh = 103.0;
  const occ::handle<Geom_OffsetSurface> offset = offset_of_a_wavy_sheet();
  BRepBuilderAPI_MakeWire wire(
      edge_on(offset, {gp_Pnt2d(0.0, kLow), gp_Pnt2d(1.0 / 3.0, kLow + kSwing), gp_Pnt2d(2.0 / 3.0, kLow - kSwing),
                       gp_Pnt2d(1.0, kLow)}),
      edge_on(offset, {gp_Pnt2d(1.0, kLow), gp_Pnt2d(1.0, kHigh)}),
      edge_on(offset, {gp_Pnt2d(1.0, kHigh), gp_Pnt2d(0.0, kHigh)}),
      edge_on(offset, {gp_Pnt2d(0.0, kHigh), gp_Pnt2d(0.0, kLow)}));
  CHECK(wire.IsDone());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(offset, wire.Wire()).Face();

  const double area = integral(0.0, 1.0, 24, [&](const double u) {
    const double from = kLow + 3.0 * kSwing * u * (1.0 - u) * (1.0 - 2.0 * u);
    const auto along_v = [&](const double v) { return area_density(offset, u, v); };
    return integral(from, 101.0, 2, along_v) + integral(101.0, kHigh, 4, along_v);
  });
  std::printf("  the piece with an S for an edge by the test's own rule: %.9f\n", area);
  check_area(face, area);
}

// A cubic of `spans` spans through poles along z, its x waving about `middle`.
occ::handle<Geom_BSplineCurve> wavy_side(const int spans, const double middle) {
  constexpr int kDegree = 3;
  NCollection_Array1<double> knots(1, spans + 1);
  NCollection_Array1<int> mults(1, spans + 1);
  clamped_knots(spans, kDegree, knots, mults);
  NCollection_Array1<gp_Pnt> poles(1, spans + kDegree);
  for (int i = 0; i < spans + kDegree; ++i) {
    poles(i + 1) = gp_Pnt(middle + 4.0 * std::sin(1.3 * i), 0.0, 2.0 * i);
  }
  return new Geom_BSplineCurve(poles, knots, mults, kDegree);
}

// The face in the plane y = 0 between the side and the line x = `inner`.
TopoDS_Face face_beside(const occ::handle<Geom_BSplineCurve>& side, const double inner) {
  const gp_Pnt low = side->StartPoint();
  const gp_Pnt high = side->EndPoint();
  const gp_Pnt inner_low(inner, 0.0, low.Z());
  const gp_Pnt inner_high(inner, 0.0, high.Z());
  BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(side).Edge(), BRepBuilderAPI_MakeEdge(high, inner_high).Edge(),
                               BRepBuilderAPI_MakeEdge(inner_high, inner_low).Edge(),
                               BRepBuilderAPI_MakeEdge(inner_low, low).Edge());
  return BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
}

void check_volume(const char* what, const TopoDS_Shape& body, const double exact) {
  CHECK(port::valid(body));
  for (const double asked : kAsked) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(body, props, asked);
    const double off = std::abs(std::abs(props.Mass()) - exact) / exact;
    std::printf("  %s asked for %g: volume %.9f, %.3g off\n", what, asked, props.Mass(), off);
    CHECK(off <= 1e-6);
  }
}

void test_volume_of_swept_bodies() {
  constexpr double kPi = 3.14159265358979323846;
  constexpr int kSpans = 40;
  constexpr double kInner = 50.0;
  const occ::handle<Geom_BSplineCurve> side = wavy_side(kSpans, 70.0);
  const TopoDS_Face profile = face_beside(side, kInner);
  // The integral over z of what `of_x` makes of the side's distance x.
  auto over_height = [&](const auto& of_x) {
    return integral(0.0, kSpans, kSpans * 2, [&](const double t) {
      gp_Pnt point;
      gp_Vec tangent;
      side->D1(t, point, tangent);
      return of_x(point.X() - kInner) * tangent.Z();
    });
  };
  check_volume("a vase", BRepPrimAPI_MakeRevol(profile, gp_Ax1(gp_Pnt(kInner, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0))).Shape(),
               over_height([&](const double x) { return kPi * x * x; }));
  check_volume("a plate", BRepPrimAPI_MakePrism(profile, gp_Vec(0.0, 7.0, 0.0)).Shape(),
               over_height([](const double x) { return 7.0 * x; }));
}

// The highest plane face of a body: the end of the bottle's neck.
TopoDS_Face highest_plane_face(const TopoDS_Shape& body) {
  TopoDS_Face highest;
  double height = 0.0;
  for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::Add(face, box);
    const double low = box.CornerMin().Z();
    if (highest.IsNull() || low > height) {
      highest = face;
      height = low;
    }
  }
  return highest;
}

// The folder of DRAW cases MITCAD_DRAW_CASES names, empty where it is not set.
std::string draw_cases() {
#ifdef _WIN32
  char* value = nullptr;
  std::size_t length = 0;
  std::string text;
  if (_dupenv_s(&value, &length, "MITCAD_DRAW_CASES") == 0 && value != nullptr) {
    text = value;
    std::free(value);
  }
  return text;
#else
  const char* value = std::getenv("MITCAD_DRAW_CASES");
  return value != nullptr ? std::string(value) : std::string();
#endif
}

void test_volume_of_a_shelled_loft() {
  const std::string folder = draw_cases();
  const std::filesystem::path file = std::filesystem::path(folder) / "5367-shell-lofted-rails-dumped.brep";
  std::error_code none;
  if (folder.empty() || !std::filesystem::exists(file, none)) {
    port::skipped("the lofted bottle is not beside the DRAW cases of this machine (MITCAD_DRAW_CASES)");
    return;
  }
  TopoDS_Shape bottle;
  BRep_Builder builder;
  CHECK(BRepTools::Read(bottle, file.string().c_str(), builder));
  NCollection_List<TopoDS_Shape> open;
  open.Append(highest_plane_face(bottle));
  for (const double wall : {2.0, 1.0}) {
    BRepOffsetAPI_MakeThickSolid shell;
    shell.MakeThickSolidByJoin(bottle, open, -wall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection);
    CHECK(shell.IsDone());
    if (!shell.IsDone()) {
      continue;
    }
    const TopoDS_Shape walled = shell.Shape();
    double least = 0.0;
    double most = 0.0;
    for (const double asked : kAsked) {
      GProp_GProps props;
      BRepGProp::VolumeProperties(walled, props, asked);
      const double volume = std::abs(props.Mass());
      std::printf("  the bottle with a wall of %g asked for %g: volume %.6f\n", wall, asked, volume);
      least = most == 0.0 ? volume : std::min(least, volume);
      most = std::max(most, volume);
    }
    CHECK(most - least <= 1e-6 * most);
    // In the OCCT lab 117342.332 and 59754.378; the first one's mesh comes to
    // 117326 at a deflection of 0.005, from below.
    const double measured = wall == 2.0 ? 117342.332 : 59754.378;
    CHECK(std::abs(most - measured) <= 1e-4 * measured);
  }
}

// How a line is run along: its speed at a parameter, and the way run until then.
struct Pace {
  std::function<double(double)> speed;
  std::function<double(double)> way;
};

// The parameters a line was asked for; its copies share them.
using Asked = std::set<double>;

// A straight line from `start` along `direction`, run along over [first, last] at
// a pace of its own.
class Paced : public Geom_Curve {
 public:
  Paced(const gp_Pnt& start, const gp_Vec& direction, double first, double last, const Pace& pace,
        const std::shared_ptr<Asked>& asked)
      : start_(start), direction_(direction), first_(first), last_(last), pace_(pace), asked_(asked) {}

  void Reverse() override { throw Standard_NotImplemented("Paced: not reversed"); }
  double ReversedParameter(const double t) const override { return first_ + last_ - t; }
  double FirstParameter() const override { return first_; }
  double LastParameter() const override { return last_; }
  bool IsClosed() const override { return false; }
  bool IsPeriodic() const override { return false; }
  GeomAbs_Shape Continuity() const override { return GeomAbs_CN; }
  bool IsCN(const int) const override { return true; }

  gp_Pnt EvalD0(const double t) const override { return start_.Translated(direction_ * pace_.way(t)); }
  ResD1 EvalD1(const double t) const override {
    asked_->insert(t);
    ResD1 result;
    result.Point = EvalD0(t);
    result.D1 = direction_ * pace_.speed(t);
    return result;
  }
  ResD2 EvalD2(const double) const override { throw Standard_NotImplemented("Paced: first derivatives only"); }
  ResD3 EvalD3(const double) const override { throw Standard_NotImplemented("Paced: first derivatives only"); }
  gp_Vec EvalDN(const double, const int) const override {
    throw Standard_NotImplemented("Paced: first derivatives only");
  }

  void Transform(const gp_Trsf&) override { throw Standard_NotImplemented("Paced: not moved"); }
  occ::handle<Geom_Geometry> Copy() const override {
    return new Paced(start_, direction_, first_, last_, pace_, asked_);
  }

  DEFINE_STANDARD_RTTI_INLINE(Paced, Geom_Curve)

 private:
  gp_Pnt start_;
  gp_Vec direction_;
  double first_;
  double last_;
  Pace pace_;
  std::shared_ptr<Asked> asked_;
};

// What the integration makes of a face swept from a paced line.
struct Swept {
  double area = 0.0;
  // The error it gives back, relative to the area.
  double error = 0.0;
  std::shared_ptr<Asked> asked = std::make_shared<Asked>();

  // How many different parameters between the two the line was asked for.
  int asked_between(double from, double to) const {
    return static_cast<int>(std::distance(asked->upper_bound(from), asked->lower_bound(to)));
  }
};

// A paced line from the first knot to the last. With a degree above 0 it is a spline
// of that degree with those knots, evaluated as the paced line: the integration
// sees the knots and the degree, and the line is asked for its points.
occ::handle<Geom_Curve> paced_line(const gp_Pnt& start, const gp_Vec& direction, const std::vector<double>& knots,
                                   int degree, const Pace& pace, const std::shared_ptr<Asked>& asked) {
  const occ::handle<Geom_Curve> line = new Paced(start, direction, knots.front(), knots.back(), pace, asked);
  if (degree == 0) {
    return line;
  }
  const int count = static_cast<int>(knots.size());
  NCollection_Array1<double> spline_knots(1, count);
  NCollection_Array1<int> mults(1, count);
  mults.Init(1);
  mults(1) = degree + 1;
  mults(count) = degree + 1;
  int i = 0;
  for (const double knot : knots) {
    spline_knots(++i) = knot;
  }
  NCollection_Array1<gp_Pnt> poles(1, count - 1 + degree);
  for (int pole = 1; pole <= poles.Upper(); ++pole) {
    poles(pole) = start.Translated(direction * static_cast<double>(pole));
  }
  const occ::handle<Geom_BSplineCurve> spline = new Geom_BSplineCurve(poles, spline_knots, mults, degree);
  const occ::handle<GeomEval_RepCurveDesc::Full> evaluated_as = new GeomEval_RepCurveDesc::Full();
  evaluated_as->Representation = line;
  spline->SetEvalRepresentation(evaluated_as);
  return occ::handle<Geom_Curve>(spline);
}

// The face without edges on the surface, measured to `precision`.
void measure(const occ::handle<Geom_Surface>& surface, double precision, Swept& swept) {
  TopoDS_Face face;
  BRep_Builder().MakeFace(face, surface, 1e-7);
  swept.asked->clear();
  GProp_GProps props;
  swept.error = BRepGProp::SurfaceProperties(face, props, precision);
  swept.area = std::abs(props.Mass());
}

// The line moved by 1 across: u is its parameter, the area the way it runs.
Swept moved_by_one(const std::vector<double>& knots, int degree, const Pace& pace, double precision) {
  Swept swept;
  const occ::handle<Geom_Curve> line =
      paced_line(gp_Pnt(0.0, 0.0, 0.0), gp_Vec(1.0, 0.0, 0.0), knots, degree, pace, swept.asked);
  const occ::handle<Geom_Surface> endless = new Geom_SurfaceOfLinearExtrusion(line, gp_Dir(0.0, 1.0, 0.0));
  measure(new Geom_RectangularTrimmedSurface(endless, knots.front(), knots.back(), 0.0, 1.0), precision, swept);
  return swept;
}

constexpr double kTurn = 2.0 * 3.14159265358979323846;

// The line turned about an axis beside it, a turn of it 1 long: v is its
// parameter, the area the way it runs.
Swept turned_by_one(const std::vector<double>& knots, int degree, const Pace& pace, double precision) {
  Swept swept;
  const occ::handle<Geom_Curve> line =
      paced_line(gp_Pnt(1.0 / kTurn, 0.0, 0.0), gp_Vec(0.0, 0.0, 1.0), knots, degree, pace, swept.asked);
  measure(new Geom_SurfaceOfRevolution(line, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0))), precision, swept);
  return swept;
}

// The speed 1 + t^degree over [0, 1].
Pace power(int degree) {
  return {[=](double t) { return 1.0 + std::pow(t, degree); },
          [=](double t) { return t + std::pow(t, degree + 1) / (degree + 1); }};
}

// By how much `points` Gauss points over [-1, 1] miss the integral of
// s^(2 points), the lowest power they are not exact for.
double missed_by(int points) {
  double missed = 2.0 / (2 * points + 1);
  for (int k = 1; k <= points; ++k) {
    missed *= static_cast<double>(k * k) / ((2 * k - 1) * (2 * k - 1));
  }
  return missed;
}

// The speed 1 + a s^(2 points) over [0, 1], s from -1 to 1, with the a at which a
// set of that many points and an exact one lie `apart` times the way apart.
Pace two_sets_apart(int points, double apart) {
  const int raised = 2 * points;
  const double a = apart / (0.5 * missed_by(points) - apart / (raised + 1));
  return {[=](double t) { return 1.0 + a * std::pow(2.0 * t - 1.0, raised); },
          [=](double t) { return t + a * (std::pow(2.0 * t - 1.0, raised + 1) + 1.0) / (2.0 * (raised + 1)); }};
}

// The speed `length`, higher by `step` times that behind each of the places.
Pace stepped(const std::vector<double>& places, double step, double length) {
  return {[=](double t) {
            double speed = 1.0;
            for (const double place : places) {
              speed += t > place ? step : 0.0;
            }
            return length * speed;
          },
          [=](double t) {
            double way = t;
            for (const double place : places) {
              way += t > place ? step * (t - place) : 0.0;
            }
            return length * way;
          }};
}

// The points of a part along u: half as many again as the degree, and three. The
// second set, two thirds as many, is then exact too for the integrand of a volume,
// of degree 3 d - 1, up to the degree d of 5: 11 points and 8. At 6, 8 of 12
// points are one short, and the part is halved.
void test_points_of_a_part_along_u() {
  for (const int degree : {5, 6}) {
    const Pace pace = power(3 * degree - 1);
    const Swept swept = moved_by_one({0.0, 1.0}, degree, pace, 1e-9);
    const int asked = swept.asked_between(0.0, 1.0);
    std::printf("  a span of degree %d: %d points, area %.12f\n", degree, asked, swept.area);
    CHECK(degree == 5 ? asked == 11 + 8 : asked > 12 + 8);
    CHECK_NEAR_TOL(swept.area, pace.way(1.0), 1e-12);
  }
}

// Along u the two sets of points agree within a hundredth of the precision asked
// for, and not less than 1e-14: asked for 1e-13 that is ten times the hundredth.
void test_tolerance_along_u() {
  struct Case {
    double precision;
    double tolerance;
    double share;
    int points;
    int fewer;
  };
  for (const Case& c : {Case{1e-6, 1e-8, 0.95, 6, 4}, Case{1e-6, 1e-8, 1.05, 6, 4}, Case{1e-13, 1e-14, 0.8, 8, 6},
                        Case{1e-13, 1e-14, 1.2, 8, 6}}) {
    const Pace pace = two_sets_apart(c.fewer, c.share * c.tolerance);
    const Swept swept = moved_by_one({0.0, 1.0}, 0, pace, c.precision);
    const int asked = swept.asked_between(0.0, 1.0);
    std::printf("  asked for %g, two sets %g apart along u: %d points\n", c.precision, c.share * c.tolerance, asked);
    CHECK(c.share < 1.0 ? asked == c.points + c.fewer : asked > 2 * (c.points + c.fewer));
    CHECK_NEAR_TOL(swept.area, pace.way(1.0), 1e-13);
  }
}

// Along an edge, or a whole face's v, the two sets agree within a tenth of the
// precision, not nine: of so many parts the errors add up.
void test_tolerance_along_v() {
  for (const double share : {0.95, 1.05}) {
    const Pace pace = two_sets_apart(8, share * 0.1 * 1e-6);
    const Swept swept = turned_by_one({0.0, 1.0}, 0, pace, 1e-6);
    const int asked = swept.asked_between(0.0, 1.0);
    std::printf("  asked for 1e-06, two sets %g apart along v: %d points\n", share * 1e-7, asked);
    CHECK(share < 1.0 ? asked == 12 + 8 : asked > 2 * (12 + 8));
    CHECK_NEAR_TOL(swept.area, pace.way(1.0), 1e-12);
  }
}

// A span between two knots along u is halved 64 times at most. The speed steps up
// at places that lie a third of the way into every part that holds them, however
// often it is halved: closing in takes one halving a level. What is left when the
// halvings are used up is in the error given back.
void test_halvings_of_a_span_along_u() {
  constexpr double kLength = 1000.0;
  const std::vector<double> two = {4.0 / 12.0, 7.0 / 12.0};
  const std::vector<double> four = {1.0 / 12.0, 4.0 / 12.0, 7.0 / 12.0, 10.0 / 12.0};
  struct Case {
    const char* what;
    std::vector<double> places;
    double step;
    std::vector<double> knots;
    double precision;
    // The least and the most the error given back may be.
    double least;
    double most;
  };
  for (const Case& c : {
           Case{"two steps, 63 halvings", two, 0.17, {0.0, 1.0}, 1e-9, 0.0, 1e-13},
           Case{"two steps, 65 halvings", two, 0.4, {0.0, 1.0}, 1e-9, 1e-11, 1e-10},
           // 87 needed: the error is more than was asked for, and says so.
           Case{"four steps in a span", four, 1.0, {0.0, 1.0}, 1e-6, 1e-6, 1e-5},
           // 43 in each span: they do not share the 64.
           Case{"four steps in two spans", four, 1.0, {0.0, 0.5, 1.0}, 1e-6, 0.0, 1e-13},
       }) {
    const Pace pace = stepped(c.places, c.step, kLength);
    const Swept swept = moved_by_one(c.knots, 2, pace, c.precision);
    const double off = std::abs(swept.area - pace.way(1.0)) / pace.way(1.0);
    std::printf("  %s, asked for %g: %.3g off, the error given back %.3g\n", c.what, c.precision, off, swept.error);
    CHECK(swept.error >= c.least && swept.error <= c.most);
    CHECK(off <= c.precision);
  }
}

// A whole face is taken between its knots along v when there are at most 975 of
// them inside: 976 parts, each of which may be halved once. With one more it is
// taken as a whole and halved into as many parts as there is room for.
void test_most_knots_a_whole_face_is_taken_between() {
  for (const int inside : {975, 976}) {
    const int spans = inside + 1;
    std::vector<double> knots;
    for (int i = 0; i <= spans; ++i) {
      knots.push_back(i);
    }
    const Pace even = {[](double) { return 1.0; }, [](double t) { return t; }};
    const Swept flat = turned_by_one(knots, 1, even, 1e-9);
    const int asked = flat.asked_between(400.0 + 1e-9, 401.0 - 1e-9);
    std::printf("  %d knots inside, even: %d points in a span\n", inside, asked);
    CHECK(inside == 975 ? asked == 12 + 8 : asked <= 1);
    CHECK_NEAR_TOL(flat.area, static_cast<double>(spans), 1e-12);

    // A wave in every span, and a rise over all of them: 33 parts are not enough.
    const Pace waves = {
        [=](double t) { return 1.0 + 0.5 * std::sin(kTurn * t + 1.0) + t / spans; },
        [=](double t) { return t + 0.5 * (std::cos(1.0) - std::cos(kTurn * t + 1.0)) / kTurn + 0.5 * t * t / spans; }};
    const Swept waved = turned_by_one(knots, 1, waves, 1e-6);
    const double off = std::abs(waved.area - 1.5 * spans) / (1.5 * spans);
    std::printf("  %d knots inside, in waves: %.3g off, the error given back %.3g\n", inside, off, waved.error);
    CHECK(off <= 1e-6);
    CHECK(waved.error <= 1e-6);
  }
}

// A part is not halved once it is no wider than 1e-7. The speed steps from 1 to 2 a
// third of the way in; the part that holds the step after 12 halvings is just
// narrower or just wider than that. Along u it is left as its points measure it,
// and is in the error given back. Along v, where the ways of both sets of points
// are added, it holds nothing at half that width.
void test_least_width_of_a_part() {
  constexpr int kLevel = 12;
  const double parts = std::pow(2.0, kLevel + 1);
  const double half = std::floor(parts / 3.0) / parts; // the half of that part with the step
  for (const double share : {0.95, 1.05}) {
    const double width = share * 1e-7;
    const Pace along_u = stepped({1.0 / 3.0}, 1.0, 0.25 * width * parts);
    const Swept moved = moved_by_one({0.0, 1.0}, 0, along_u, 1e-9);
    const int asked_u = moved.asked_between(half, half + 1.0 / parts);
    const Pace along_v = stepped({1.0 / 3.0}, 1.0, 0.125 * width * parts);
    const Swept turned = turned_by_one({0.0, 1.0}, 0, along_v, 1e-9);
    const int asked_v = turned.asked_between(half, half + 1.0 / parts);
    const double left_out = along_v.way(1.0) - turned.area;
    std::printf("  a part %g wide: %d points in its half along u, the error given back %.3g\n", width, asked_u,
                moved.error);
    std::printf("  half as wide along v: %d points in its half, %.3g left out\n", asked_v, left_out);
    // Halved, its half has its own 10 points along u and 20 along v as well.
    CHECK(share < 1.0 ? asked_u < 17 : asked_u > 17);
    CHECK(share < 1.0 ? asked_v < 26 : asked_v > 26);
    CHECK(moved.error > 1e-6);
    CHECK_NEAR_TOL(moved.area, along_u.way(1.0), 1e-4);
    CHECK(left_out > 0.0 && left_out <= 1e-7);
  }
}

} // namespace

MITCAD_PORT_TEST("7422", test_area_of_an_offset_face_of_many_spans);
MITCAD_PORT_TEST("7422", test_area_beside_an_edge_that_turns_back);
MITCAD_PORT_TEST("7422", test_volume_of_swept_bodies);
MITCAD_PORT_TEST("7422", test_volume_of_a_shelled_loft);
MITCAD_PORT_TEST("7422", test_points_of_a_part_along_u);
MITCAD_PORT_TEST("7422", test_tolerance_along_u);
MITCAD_PORT_TEST("7422", test_tolerance_along_v);
MITCAD_PORT_TEST("7422", test_halvings_of_a_span_along_u);
MITCAD_PORT_TEST("7422", test_most_knots_a_whole_face_is_taken_between);
MITCAD_PORT_TEST("7422", test_least_width_of_a_part);
