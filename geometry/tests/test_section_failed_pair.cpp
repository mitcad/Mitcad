// SPDX-License-Identifier: MIT
// A section whose plane could not be intersected with one of the body's
// faces (mitcad#6115).
//
// A reported loft's section came back empty, without a message: the
// intersection of the plane and one side wall had thrown inside OCCT, whose
// booleans record a warning for that pair of faces and go on without its
// curve (mitcad#6113 mended that intersection). A section or a clip that
// lost such a curve is refused in words now.
//
// Here one wall of a box of 10 x 20 x 30 mm lies on a surface of a kind
// OCCT does not know. Its intersection with a plane asks for the surface's
// continuity, which throws for such a kind (GeomAdaptor_Surface::UContinuity),
// so that this pair of faces fails every time. The same box on its own
// planes is the control.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Geometry.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Message_Report.hxx>
#include <NCollection_List.hxx>
#include <Standard_NotImplemented.hxx>
#include <Standard_Type.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../analysis/src/failed_pairs.hpp"
#include "bundled_test.hpp"
#include "mitcad/analysis/common.hpp"
#include "mitcad/analysis/section.hpp"

namespace {

using mitcad::analysis::Plane;
using mitcad::analysis::detail::crossing_lost;

const char* const kReason = "the plane could not be intersected with one of the faces";

int failures = 0;

void check(bool ok, const char* expression, int line) {
  if (!ok) {
    std::fprintf(stderr, "test_section_failed_pair.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool close_to(double value, double wanted) { return std::abs(value - wanted) <= 1e-5 * wanted; }

// The surface `basis` as a surface of a kind OCCT does not know, evaluated
// through these calls.
class UnknownKind final : public Geom_Surface {
public:
  explicit UnknownKind(const occ::handle<Geom_Surface>& basis) : m_basis(basis) {}

  void UReverse() override { throw Standard_NotImplemented("the test surface is not reversed"); }
  double UReversedParameter(const double u) const override { return u; }
  void VReverse() override { throw Standard_NotImplemented("the test surface is not reversed"); }
  double VReversedParameter(const double v) const override { return v; }
  void Bounds(double& u1, double& u2, double& v1, double& v2) const override { m_basis->Bounds(u1, u2, v1, v2); }
  bool IsUClosed() const override { return false; }
  bool IsVClosed() const override { return false; }
  bool IsUPeriodic() const override { return false; }
  bool IsVPeriodic() const override { return false; }
  occ::handle<Geom_Curve> UIso(const double u) const override { return m_basis->UIso(u); }
  occ::handle<Geom_Curve> VIso(const double v) const override { return m_basis->VIso(v); }
  GeomAbs_Shape Continuity() const override { return m_basis->Continuity(); }
  bool IsCNu(const int n) const override { return m_basis->IsCNu(n); }
  bool IsCNv(const int n) const override { return m_basis->IsCNv(n); }

  gp_Pnt EvalD0(const double u, const double v) const override { return m_basis->EvalD0(u, v); }
  ResD1 EvalD1(const double u, const double v) const override {
    return m_basis->EvalD1(u, v);
  }
  ResD2 EvalD2(const double u, const double v) const override {
    return m_basis->EvalD2(u, v);
  }
  ResD3 EvalD3(const double u, const double v) const override {
    return m_basis->EvalD3(u, v);
  }
  gp_Vec EvalDN(const double u, const double v, const int nu, const int nv) const override {
    return m_basis->EvalDN(u, v, nu, nv);
  }

  void Transform(const gp_Trsf& t) override { m_basis->Transform(t); }
  occ::handle<Geom_Geometry> Copy() const override {
    return new UnknownKind(occ::down_cast<Geom_Surface>(m_basis->Copy()));
  }

  DEFINE_STANDARD_RTTI_INLINE(UnknownKind, Geom_Surface)

private:
  occ::handle<Geom_Surface> m_basis;
};

// The face of `solid` whose points all have x = 10.
TopoDS_Face wall_of(const TopoDS_Shape& solid) {
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    const mitcad::analysis::Bounds box = mitcad::analysis::bounds(it.Current());
    if (std::abs(box.min.x - 10.0) < 1e-6) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

// The box from the origin to (10, 20, 30).
TopoDS_Shape intact_box() { return BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 10.0, 20.0, 30.0).Shape(); }

// The same box with its wall at x = 10 on a surface of an unknown kind.
TopoDS_Shape broken_box() {
  const TopoDS_Shape solid = intact_box();
  const TopoDS_Face wall = wall_of(solid);
  CHECK(!wall.IsNull());
  // The wall's plane with bounds, as the new surface's basis: the edges'
  // curves in its parameters stay the plane's.
  TopLoc_Location location;
  const occ::handle<Geom_Surface> plane = BRep_Tool::Surface(wall, location);
  const occ::handle<Geom_Surface> surface =
      new UnknownKind(new Geom_RectangularTrimmedSurface(plane, -100.0, 100.0, -100.0, 100.0));
  std::vector<std::pair<TopoDS_Edge, occ::handle<Geom2d_Curve>>> sides;
  for (TopExp_Explorer it(wall, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(it.Current());
    double first = 0.0;
    double last = 0.0;
    sides.emplace_back(edge, BRep_Tool::CurveOnSurface(edge, wall, first, last));
  }
  const double tolerance = BRep_Tool::Tolerance(wall);
  const BRep_Builder builder;
  builder.UpdateFace(wall, surface, location, tolerance);
  for (const auto& [edge, curve] : sides) {
    builder.UpdateEdge(edge, curve, surface, location, tolerance);
  }
  return solid;
}

// The message of the Error `work` throws; empty when it throws none.
template <class Work>
std::string refusal(Work&& work) {
  try {
    work();
  } catch (const mitcad::analysis::Error& error) {
    std::printf("  refused: %s\n", error.what());
    return error.what();
  }
  return std::string();
}

const Plane kAcross{{0, 0, 10}, {0, 0, 1}};

// The section of the box and of its shell: refused in words when the wall
// could not be intersected.
void test_section() {
  using mitcad::analysis::section;
  const mitcad::analysis::Section right = section(intact_box(), kAcross);
  CHECK(right.edge_count == 4 && right.face_count == 1);
  CHECK(close_to(right.area, 200.0) && close_to(right.length, 60.0));

  const TopoDS_Shape broken = broken_box();
  const std::string wanted = std::string("the section could not be computed: ") + kReason;
  CHECK(refusal([&] { section(broken, kAcross); }) == wanted);
  // A surface body, which has the curves only.
  const TopoDS_Shape shell = TopExp_Explorer(broken, TopAbs_SHELL).Current();
  CHECK(refusal([&] { section(shell, kAcross); }) == wanted);
  // A strip across the wall.
  CHECK(refusal([&] { mitcad::analysis::section_within(broken, kAcross, {{1, 0, 0}, 5.0, 15.0}); }) == wanted);
}

// The common of a piece of the plane at height z and the solid, which gives
// a section its faces: whether OCCT warns that a pair failed, and whether
// that counts.
void check_common(const char* what, const TopoDS_Shape& solid, double z, bool warned, bool lost) {
  const TopoDS_Face disk =
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(5, 10, z), gp_Dir(0, 0, 1)), -50.0, 50.0, -50.0, 50.0).Face();
  BRepAlgoAPI_Common common;
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(disk);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(solid);
  common.SetArguments(objects);
  common.SetTools(tools);
  common.SetNonDestructive(true);
  common.Build();
  const bool failed = common.HasWarning(STANDARD_TYPE(BOPAlgo_AlertIntersectionOfPairOfShapesFailed));
  const bool counts = crossing_lost(common.GetReport());
  std::printf("%s: done %d, errors %d, a failed pair %d, a lost crossing %d\n", what, common.IsDone() ? 1 : 0,
              common.HasErrors() ? 1 : 0, failed ? 1 : 0, counts ? 1 : 0);
  CHECK(failed == warned);
  CHECK(counts == lost);
}

void test_common() {
  check_common("the box", intact_box(), 10.0, false, false);
  check_common("the box with the broken wall", broken_box(), 10.0, true, true);
  // Along the wall's lower edge: the pair fails, and nothing is lost.
  check_common("the plane along the broken wall's edge", broken_box(), 0.0, true, false);
}

// A clip: each attempt that lost the curve is refused, and with all of them
// the clip.
void test_clip() {
  using mitcad::analysis::ClipAttempt;
  const TopoDS_Shape broken = broken_box();
  for (const ClipAttempt attempt : {ClipAttempt::Plain, ClipAttempt::Fuzzy, ClipAttempt::Moved}) {
    const std::string one = refusal([&] { mitcad::analysis::clip_by(broken, kAcross, attempt); });
    CHECK(one.find(kReason) != std::string::npos);
  }
  const std::string all = refusal([&] { mitcad::analysis::clip(broken, kAcross); });
  CHECK(all == std::string("the shape could not be clipped (plain cut: ") + kReason + "; fuzzy cut: " + kReason +
                   "; plane moved: " + kReason + ")");
  CHECK(refusal([&] { mitcad::analysis::clip(intact_box(), kAcross); }).empty());
}

// A boolean's report that warns of the failed intersection of two shapes.
occ::handle<Message_Report> failed_pair(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  TopoDS_Compound pair;
  const BRep_Builder builder;
  builder.MakeCompound(pair);
  builder.Add(pair, a);
  builder.Add(pair, b);
  const occ::handle<Message_Report> report = new Message_Report;
  report->AddAlert(Message_Warning, new BOPAlgo_AlertIntersectionOfPairOfShapesFailed(pair));
  return report;
}

// Which failed pairs count: faces that cross each other, not those that
// only touch or pass, no other shapes and no other warnings.
void test_which_pairs_count() {
  const TopoDS_Face wall = wall_of(intact_box());
  // A piece of the plane at height z, its x from `from` to `to`.
  const auto piece = [](double z, double from, double to) {
    return BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1)), from, to, -50.0, 50.0).Face();
  };
  CHECK(crossing_lost(failed_pair(piece(10.0, -50.0, 50.0), wall)));
  CHECK(crossing_lost(failed_pair(wall, piece(10.0, -50.0, 50.0))));
  // The whole plane, as a section's curves take it.
  const TopoDS_Face whole = BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0, 0, 10), gp_Dir(0, 0, 1))).Face();
  CHECK(crossing_lost(failed_pair(wall, whole)));

  // Along the wall's lower and upper edge, and within tolerance of it.
  CHECK(!crossing_lost(failed_pair(piece(0.0, -50.0, 50.0), wall)));
  CHECK(!crossing_lost(failed_pair(piece(30.0, -50.0, 50.0), wall)));
  CHECK(!crossing_lost(failed_pair(piece(5e-8, -50.0, 50.0), wall)));
  CHECK(crossing_lost(failed_pair(piece(1e-3, -50.0, 50.0), wall)));
  // Ending before the wall and at it.
  CHECK(!crossing_lost(failed_pair(piece(10.0, -50.0, 5.0), wall)));
  CHECK(!crossing_lost(failed_pair(piece(10.0, -50.0, 10.0), wall)));

  // An edge and a face, another warning, no warning, no report.
  const TopoDS_Shape edge = TopExp_Explorer(wall, TopAbs_EDGE).Current();
  CHECK(!crossing_lost(failed_pair(edge, piece(10.0, -50.0, 50.0))));
  const occ::handle<Message_Report> other = new Message_Report;
  CHECK(!crossing_lost(other));
  other->AddAlert(Message_Warning, new BOPAlgo_AlertTooSmallEdge(edge));
  CHECK(!crossing_lost(other));
  CHECK(!crossing_lost(occ::handle<Message_Report>()));
}

} // namespace

MITCAD_BUNDLED_TEST(section_failed_pair) {
  try {
    test_which_pairs_count();
    test_section();
    test_common();
    test_clip();
  } catch (const std::exception& error) {
    std::fprintf(stderr, "unexpected exception: %s\n", error.what());
    return 1;
  }
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("ok\n");
  return 0;
}
