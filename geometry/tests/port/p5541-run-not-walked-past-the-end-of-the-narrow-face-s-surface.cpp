// SPDX-License-Identifier: MIT
// Port patch 5541: a run of a rounding whose contact crossed a narrow face's
// tangent edge and came back (patch 0870's KeepFacesAcrossTangentEdges) is
// not walked again on the narrow face's surface where that surface is a
// B-spline that does not go on as the face's geometry past that edge: its
// domain ends before the run's contact on the face beyond, or it goes on
// there only as a tangent extension (mitcad#5541, follow-up of
// mitcad#5536).
//
// 0870 walks such a run again on the narrow face's surface "unbounded", its
// natural domain. Where that domain ends at the edge, the walk runs up to
// the bound and fails there. A rounding's B-spline surface goes on past its
// face as the extension the fillet gives it (GeomLib::ExtendSurfByLength,
// C1): on a reported handle's groove floor rounding (degree 2 x 10, a knot
// of multiplicity 9 at each end of the face) the run's contact on the face
// beyond lay on that extension, the walk there nearly stood still and the
// approximation of the walked line ran to 5000 spans before it failed, 1 to
// 2 s per run, the run then left as it was. With the patch a few
// projections of the contact on the face beyond show either, and the walk
// is not made: the result is the same, without the seconds.
//
// The body: 0870's block (geometry.fillet_tangent_overflow), 20 high on a
// plan from its front wall y = 0 back to an arc through (-20, 14), (0, 8)
// and (20, 14), the top's edge with the arc's wall rounded with 6, so that
// the top's flat part is 2 wide in the middle and 7 at the ends. Here that
// flat part is a planar B-spline face ruled between the front edge and the
// rim's tangent arc, its domain ending at the arc: the same body, its top's
// surface ending where the rim begins. The front edge rounded with 3: its
// contact runs 3 from the front wall, off the top's flat part across the
// tangent arc for |x| up to 8.47, the first walk rolling the ball on over
// the rim there.
//
// Checks, with the fillet walk traced (MITCAD_TRACE_FILLET_WALK, the
// standard error read back): the rounding is built and valid, and the trace
// says that the run is not walked again (without the patch nothing says so:
// the run is walked and fails). The same with the top's B-spline extended 3
// past the arc as a tangent extension, the face still ending at the arc:
// the trace says the contact lies on that extension. On 0870's own block,
// whose top is a plane,
// the trace says nothing of the kind: an analytic surface is walked as
// before (its result is 0870's test).

#include <chrono>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <functional>
#include <string>
#include <system_error>

#ifdef _WIN32
#include <io.h>
#include <stdlib.h>
#else
#include <stdlib.h>
#include <unistd.h>
#endif

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomConvert.hxx>
#include <GeomLib.hxx>
#include <Geom_BoundedSurface.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHeight = 20.0;
constexpr double kRim    = 6.0;
constexpr double kRadius = 3.0;

const char* const kNotWalked = "the run is not walked again";

// The edge of the shape whose middle (by parameter) lies nearest to p.
TopoDS_Edge edge_near(const TopoDS_Shape& shape, const gp_Pnt& p) {
  TopoDS_Edge best;
  double      nearest = 1e100;
  for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge&            edge = TopoDS::Edge(e.Current());
    double                        a = 0.0, b = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, a, b);
    if (curve.IsNull()) {
      continue;
    }
    const double distance = curve->Value(0.5 * (a + b)).Distance(p);
    if (distance < nearest) {
      nearest = distance;
      best    = edge;
    }
  }
  return best;
}

// 0870's block: the top's flat part a plane.
TopoDS_Shape rimmed_block() {
  const gp_Pnt            a(-20, 0, 0), b(20, 0, 0), c(20, 14, 0), d(-20, 14, 0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(a, b).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(b, c).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(c, gp_Pnt(0, 8, 0), d).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(d, a).Edge());
  const TopoDS_Face  plan  = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape block = BRepPrimAPI_MakePrism(plan, gp_Vec(0, 0, kHeight)).Shape();
  BRepFilletAPI_MakeFillet rim(block);
  rim.Add(kRim, edge_near(block, gp_Pnt(0, 8, kHeight)));
  return port::built(rim, "rim");
}

// The top's flat part of the block: its planar face at z = kHeight.
TopoDS_Face top_face(const TopoDS_Shape& block) {
  for (TopExp_Explorer e(block, TopAbs_FACE); e.More(); e.Next()) {
    const TopoDS_Face&  face = TopoDS::Face(e.Current());
    BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1e-9
        && std::abs(surface.Plane().Location().Z() - kHeight) < 1e-7) {
      return face;
    }
  }
  return TopoDS_Face();
}

// The surface ruled between the front edge's line (v = 0) and the rim's
// tangent arc (v = 1, the top's edge from x = -20 to x = 20 whose middle
// lies off the front), both from x = -20 to x = 20: the arc as its rational
// B-spline, the line with the arc's knots and weights and its poles on the
// line (the arc's x, monotonic), so the ruled surface lies in the top's
// plane and its domain ends at the arc. Null when the top has no such edge.
occ::handle<Geom_BSplineSurface> top_ruled_to_the_rim(const TopoDS_Face& top) {
  for (TopExp_Explorer e(top, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge&      edge = TopoDS::Edge(e.Current());
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt            p0 = curve.Value(curve.FirstParameter()), p1 = curve.Value(curve.LastParameter());
    const gp_Pnt            pm = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(std::abs(p0.X()) - 20.0) > 1e-6 || std::abs(std::abs(p1.X()) - 20.0) > 1e-6
        || std::abs(p0.X() - p1.X()) < 1.0 || pm.Y() < 1.0) {
      continue;
    }
    double                         first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve>  rim   = BRep_Tool::Curve(edge, first, last);
    occ::handle<Geom_BSplineCurve> arc =
      rim.IsNull() ? occ::handle<Geom_BSplineCurve>()
                   : GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(rim, first, last));
    if (arc.IsNull()) {
      return occ::handle<Geom_BSplineSurface>();
    }
    if (arc->StartPoint().X() > arc->EndPoint().X()) {
      arc->Reverse();
    }
    const int                  n = arc->NbPoles();
    NCollection_Array2<gp_Pnt> poles(1, n, 1, 2);
    NCollection_Array2<double> weights(1, n, 1, 2);
    for (int k = 1; k <= n; ++k) {
      const gp_Pnt p = arc->Pole(k);
      // (The line's ends exactly at the front corners.)
      const double x = k == 1 ? -20.0 : (k == n ? 20.0 : p.X());
      poles(k, 1)    = gp_Pnt(x, 0.0, kHeight);
      poles(k, 2)    = p;
      weights(k, 1)  = arc->Weight(k);
      weights(k, 2)  = arc->Weight(k);
    }
    const NCollection_Array1<double>& uknots = arc->Knots();
    const NCollection_Array1<int>&    umults = arc->Multiplicities();
    NCollection_Array1<double>        vknots(1, 2);
    NCollection_Array1<int>    vmults(1, 2);
    vknots(1) = 0.0;
    vknots(2) = 1.0;
    vmults(1) = 2;
    vmults(2) = 2;
    return new Geom_BSplineSurface(poles, weights, uknots, vknots, umults, vmults, arc->Degree(), 1);
  }
  return occ::handle<Geom_BSplineSurface>();
}

// The block with its top's flat part replaced by a face on the ruled
// B-spline surface (its natural bounds), sewn with the block's other faces
// and the tangency of its edges encoded; null when that fails. With
// `extension` > 0 the surface goes on past the rim's tangent arc by that
// length as a tangent extension (GeomLib::ExtendSurfByLength, C1, as the
// fillet extends a rounding's surface), the face still ending at the arc.
TopoDS_Shape block_with_a_spline_top(const TopoDS_Shape& block, const double extension = 0.0) {
  const TopoDS_Face top = top_face(block);
  if (top.IsNull()) {
    return TopoDS_Shape();
  }
  const occ::handle<Geom_BSplineSurface> ruled = top_ruled_to_the_rim(top);
  if (ruled.IsNull()) {
    return TopoDS_Shape();
  }
  TopoDS_Face spline_top;
  if (extension > 0.0) {
    occ::handle<Geom_BoundedSurface> extended = occ::down_cast<Geom_BSplineSurface>(ruled->Copy());
    GeomLib::ExtendSurfByLength(extended, extension, 1, false, true);
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    ruled->Bounds(u0, u1, v0, v1);
    spline_top = BRepBuilderAPI_MakeFace(extended, u0, u1, v0, v1, 1e-7).Face();
  } else {
    spline_top = BRepBuilderAPI_MakeFace(ruled, 1e-7).Face();
  }
  BRepBuilderAPI_Sewing sewing(1e-6);
  for (TopExp_Explorer e(block, TopAbs_FACE); e.More(); e.Next()) {
    if (!e.Current().IsSame(top)) {
      sewing.Add(e.Current());
    }
  }
  sewing.Add(spline_top);
  sewing.Perform();
  const TopoDS_Shape sewn = sewing.SewedShape();
  if (sewn.IsNull() || sewn.ShapeType() != TopAbs_SHELL) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakeSolid solid(TopoDS::Shell(sewn));
  if (!solid.IsDone()) {
    return TopoDS_Shape();
  }
  TopoDS_Solid body = solid.Solid();
  BRepLib::OrientClosedSolid(body);
  BRepLib::EncodeRegularity(body, 1e-6);
  return body;
}

void set_environment(const char* name, const char* value) {
#ifdef _WIN32
  _putenv_s(name, value);
#else
  if (value[0] == '\0') {
    unsetenv(name);
  } else {
    setenv(name, value, 1);
  }
#endif
}

// What `run` writes on the standard error with the fillet walk traced
// (MITCAD_TRACE_FILLET_WALK): the standard error sent to a file of its own
// meanwhile and read back.
std::string traced(const std::function<void()>& run) {
  std::error_code       error;
  const auto            stamp = std::chrono::steady_clock::now().time_since_epoch().count();
  std::filesystem::path path  = std::filesystem::temp_directory_path(error);
  if (error) {
    path = std::filesystem::current_path();
  }
  path /= "mitcad-p5541-trace-" + std::to_string(static_cast<long long>(stamp)) + ".txt";
  std::FILE* file = nullptr;
#ifdef _MSC_VER
  if (fopen_s(&file, path.string().c_str(), "w+") != 0) {
    file = nullptr;
  }
#else
  file = std::fopen(path.string().c_str(), "w+");
#endif
  if (file == nullptr) {
    std::fprintf(stderr, "traced: cannot open %s\n", path.string().c_str());
    return std::string();
  }
  std::fflush(stderr);
#ifdef _WIN32
  const int saved      = _dup(_fileno(stderr));
  const bool redirected = saved >= 0 && _dup2(_fileno(file), _fileno(stderr)) == 0;
#else
  const int saved      = dup(fileno(stderr));
  const bool redirected = saved >= 0 && dup2(fileno(file), fileno(stderr)) >= 0;
#endif
  set_environment("MITCAD_TRACE_FILLET_WALK", "1");
  run();
  set_environment("MITCAD_TRACE_FILLET_WALK", "");
  std::fflush(stderr);
  if (saved >= 0) {
#ifdef _WIN32
    _dup2(saved, _fileno(stderr));
    _close(saved);
#else
    if (dup2(saved, fileno(stderr)) < 0) {
      std::fputs("traced: the standard error not restored\n", stdout);
    }
    close(saved);
#endif
  }
  std::string text;
  if (redirected) {
    std::rewind(file);
    char buffer[4096];
    for (std::size_t got = 0; (got = std::fread(buffer, 1, sizeof buffer, file)) > 0;) {
      text.append(buffer, got);
    }
  }
  std::fclose(file);
  std::filesystem::remove(path, error);
  return text;
}

// The trace's lines that start with `prefix`, for the log.
void print_lines(const std::string& text, const char* prefix) {
  std::size_t start = 0;
  while (start < text.size()) {
    std::size_t end = text.find('\n', start);
    if (end == std::string::npos) {
      end = text.size();
    }
    const std::string line = text.substr(start, end - start);
    if (line.rfind(prefix, 0) == 0) {
      std::printf("  %s\n", line.c_str());
    }
    start = end + 1;
  }
}

// The front edge of `body` rounded with kRadius, the walk traced: the
// result (null when it fails) and the trace.
TopoDS_Shape front_rounded(const TopoDS_Shape& body, std::string& trace) {
  TopoDS_Shape result;
  trace = traced([&]() {
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.Add(kRadius, edge_near(body, gp_Pnt(0, 0, kHeight)));
    result = port::built(fillet, "fillet");
  });
  return result;
}

void test_run_not_walked_past_the_end_of_a_spline_top() {
  const TopoDS_Shape block = rimmed_block();
  CHECK(port::valid(block));
  if (block.IsNull()) {
    return;
  }
  const TopoDS_Shape body = block_with_a_spline_top(block);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  // The same body, its top's flat part a B-spline face.
  CHECK(port::count_of(body, TopAbs_FACE) == port::count_of(block, TopAbs_FACE));
  CHECK_NEAR_TOL(port::volume_of(body), port::volume_of(block), 1e-7);
  int splines = 0;
  for (TopExp_Explorer e(body, TopAbs_FACE); e.More(); e.Next()) {
    splines += BRepAdaptor_Surface(TopoDS::Face(e.Current())).GetType() == GeomAbs_BSplineSurface ? 1 : 0;
  }
  CHECK(splines == 1);
  std::string        trace;
  const TopoDS_Shape result = front_rounded(body, trace);
  std::printf("the spline top's front edge rounded: %s, %zu bytes of trace\n",
              result.IsNull() ? "failed" : "built", trace.size());
  print_lines(trace, "fillet kept face");
  CHECK(port::valid(result));
  CHECK(trace.find(kNotWalked) != std::string::npos);
}

void test_run_not_walked_on_a_tangent_extension_of_a_spline_top() {
  const TopoDS_Shape block = rimmed_block();
  CHECK(port::valid(block));
  if (block.IsNull()) {
    return;
  }
  const TopoDS_Shape body = block_with_a_spline_top(block, 3.0);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  // The same body, its top's flat part a face ending at the arc on a
  // B-spline that goes on past it, with a knot of continuity C1 or less at
  // the arc.
  CHECK(port::count_of(body, TopAbs_FACE) == port::count_of(block, TopAbs_FACE));
  CHECK_NEAR_TOL(port::volume_of(body), port::volume_of(block), 1e-7);
  bool extended = false;
  for (TopExp_Explorer e(body, TopAbs_FACE); e.More(); e.Next()) {
    const BRepAdaptor_Surface adaptor(TopoDS::Face(e.Current()));
    if (adaptor.GetType() != GeomAbs_BSplineSurface) {
      continue;
    }
    const occ::handle<Geom_BSplineSurface> spline = adaptor.BSpline();
    double                                 u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    spline->Bounds(u0, u1, v0, v1);
    for (int k = 2; k < spline->NbVKnots(); ++k) {
      extended = extended
                 || (std::abs(spline->VKnot(k) - 1.0) < 1e-9 && spline->VDegree() - spline->VMultiplicity(k) < 2
                     && v1 > 1.0 + 1e-6);
    }
  }
  CHECK(extended);
  std::string        trace;
  const TopoDS_Shape result = front_rounded(body, trace);
  std::printf("the extended spline top's front edge rounded: %s, %zu bytes of trace\n",
              result.IsNull() ? "failed" : "built", trace.size());
  print_lines(trace, "fillet kept face");
  CHECK(port::valid(result));
  CHECK(trace.find("tangent extension") != std::string::npos);
  CHECK(trace.find(kNotWalked) != std::string::npos);
}

void test_run_on_a_plane_top_walked_as_before() {
  const TopoDS_Shape block = rimmed_block();
  CHECK(port::valid(block));
  if (block.IsNull()) {
    return;
  }
  std::string        trace;
  const TopoDS_Shape result = front_rounded(block, trace);
  std::printf("the plane top's front edge rounded: %s, %zu bytes of trace\n",
              result.IsNull() ? "failed" : "built", trace.size());
  print_lines(trace, "fillet kept face");
  CHECK(port::valid(result));
  CHECK(trace.find(kNotWalked) == std::string::npos);
}

} // namespace

MITCAD_PORT_TEST("5541", test_run_not_walked_past_the_end_of_a_spline_top);
MITCAD_PORT_TEST("5541", test_run_on_a_plane_top_walked_as_before);
MITCAD_PORT_TEST("5541", test_run_not_walked_on_a_tangent_extension_of_a_spline_top);
