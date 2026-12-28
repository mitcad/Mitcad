// SPDX-License-Identifier: MIT
#include "canonical.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <map>
#include <memory>
#include <optional>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepTools.hxx>
#include <BRepTools_Modification.hxx>
#include <BRepTools_Modifier.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <ElCLib.hxx>
#include <ElSLib.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomConvert_ConvType.hxx>
#include <GeomConvert_CurveToAnaCurve.hxx>
#include <GeomConvert_SurfToAnaSurf.hxx>
#include <GeomProjLib.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <Geom_ElementarySurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_BezierCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeConstruct_ProjectCurveOnSurface.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "face_join.hpp"
#include "mitcad/analysis/common.hpp"
#include "mitcad/geometry/cancel.hpp"

namespace mitcad::geometry::detail {
namespace {

template <class T>
using ShapeData = NCollection_DataMap<TopoDS_Shape, T, TopTools_ShapeMapHasher>;

// A surface or curve is exactly analytic within this (OCCT's confusion
// tolerance): the roundings OCCT walks as B-splines lie within 1e-13 of
// their cylinders, their arcs within 1e-8 of their circles.
constexpr double kExact = 1e-7;

// The tolerances within which a walked face of a fillet or chamfer is taken
// as the analytic surface it lies on (canonical_walked), smallest first:
// OCCT approximates a walked blend within its 3D approximation tolerance,
// 1e-4 at BRepFilletAPI_MakeFillet::SetParams' defaults, 1e-5 and 1e-6 at
// the finer and tighter parameters dressup.cpp builds with where the
// defaults fail (kFinerWalk, kTight). The walked surface is the blend only
// within that tolerance, so an analytic surface within it is the blend as
// closely (mitcad#4834).
constexpr double kWalked[] = {1e-6, 1e-5, 1e-4};

// Whether MITCAD_DRESSUP_TRACE is set (not empty): canonical_walked prints
// a "dressup-trace:" line on standard error for each face it converts or
// leaves, with the faces' names.
bool walked_trace_on() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DRESSUP_TRACE") != 0 || value == nullptr) {
      return false;
    }
    const bool set = value[0] != '\0';
    std::free(value);
    return set;
#else
    const char* value = std::getenv("MITCAD_DRESSUP_TRACE");
    return value != nullptr && value[0] != '\0';
#endif
  }();
  return on;
}

std::string trace_names(const NameList& names) {
  std::string out = "[";
  for (std::size_t i = 0; i < names.size(); ++i) {
    out += (i == 0 ? "" : ", ") + names[i];
  }
  return out + "]";
}

constexpr double kPi = 3.14159265358979323846;

bool spline_surface(const occ::handle<Geom_Surface>& surface) {
  return surface->IsKind(STANDARD_TYPE(Geom_BSplineSurface)) || surface->IsKind(STANDARD_TYPE(Geom_BezierSurface));
}

bool spline_curve(occ::handle<Geom_Curve> curve) {
  while (curve->IsKind(STANDARD_TYPE(Geom_TrimmedCurve))) {
    curve = occ::down_cast<Geom_TrimmedCurve>(curve)->BasisCurve();
  }
  return curve->IsKind(STANDARD_TYPE(Geom_BSplineCurve)) || curve->IsKind(STANDARD_TYPE(Geom_BezierCurve));
}

// The polynomial pieces of a spline along one parameter: its distinct knots
// and its degree, with its period where it repeats. Degree 0 for anything
// but a B-spline or Bezier, which has no pieces to look into.
struct SplinePieces {
  std::vector<double> knots;
  int degree = 0;
  double period = 0.0;
};

// The pieces of a surface along u or v.
SplinePieces surface_pieces(occ::handle<Geom_Surface> surface, bool in_u) {
  for (auto trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(surface); !trimmed.IsNull();
       trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  SplinePieces out;
  if (const auto spline = occ::down_cast<Geom_BSplineSurface>(surface); !spline.IsNull()) {
    const int count = in_u ? spline->NbUKnots() : spline->NbVKnots();
    for (int i = 1; i <= count; ++i) {
      out.knots.push_back(in_u ? spline->UKnot(i) : spline->VKnot(i));
    }
    out.degree = in_u ? spline->UDegree() : spline->VDegree();
    if (in_u ? spline->IsUPeriodic() : spline->IsVPeriodic()) {
      out.period = out.knots.back() - out.knots.front();
    }
  } else if (const auto bezier = occ::down_cast<Geom_BezierSurface>(surface); !bezier.IsNull()) {
    out.knots = {0.0, 1.0};
    out.degree = in_u ? bezier->UDegree() : bezier->VDegree();
  }
  return out;
}

// The pieces of a curve, in space or in a surface's parameters.
template <class Trimmed, class BSpline, class Bezier, class Curve>
SplinePieces curve_pieces(occ::handle<Curve> curve) {
  for (auto trimmed = occ::down_cast<Trimmed>(curve); !trimmed.IsNull(); trimmed = occ::down_cast<Trimmed>(curve)) {
    curve = trimmed->BasisCurve();
  }
  SplinePieces out;
  if (const auto spline = occ::down_cast<BSpline>(curve); !spline.IsNull()) {
    for (int i = 1; i <= spline->NbKnots(); ++i) {
      out.knots.push_back(spline->Knot(i));
    }
    out.degree = spline->Degree();
    if (spline->IsPeriodic()) {
      out.period = out.knots.back() - out.knots.front();
    }
  } else if (const auto bezier = occ::down_cast<Bezier>(curve); !bezier.IsNull()) {
    out.knots = {0.0, 1.0};
    out.degree = bezier->Degree();
  }
  return out;
}

// Adds to `out` the knots from `first` to `last`, a periodic spline's in
// every period between them.
void add_knots_between(const SplinePieces& pieces, double first, double last, std::vector<double>& out) {
  if (pieces.knots.empty()) {
    return;
  }
  const bool repeats = pieces.period > 0.0;
  const double from = repeats ? std::floor((first - pieces.knots.back()) / pieces.period) : 0.0;
  const double to = repeats ? std::ceil((last - pieces.knots.front()) / pieces.period) : 0.0;
  for (double turn = from; turn <= to; turn += 1.0) {
    for (const double knot : pieces.knots) {
      const double at = knot + turn * pieces.period;
      if (at >= first && at <= last) {
        out.push_back(at);
      }
    }
  }
}

// Parameters from `first` to `last` in order, each once.
void put_in_order(std::vector<double>& parameters, double first, double last) {
  for (double& parameter : parameters) {
    parameter = std::clamp(parameter, first, last);
  }
  std::sort(parameters.begin(), parameters.end());
  const double same = 1e-12 * (last - first);
  parameters.erase(std::unique(parameters.begin(), parameters.end(),
                               [same](double a, double b) { return b - a <= same; }),
                   parameters.end());
}

// Adds to `out` the points at which one polynomial piece of `degree` is
// measured, its ends among them: the extrema of the Chebyshev polynomial of
// twice the degree. A polynomial of the degree is nowhere on the piece more
// than 1 / cos(45 degrees) = 1.42 times as large as at the largest of them,
// so that no bulge of the piece lies between them unseen.
void add_piece_points(double first, double last, int degree, std::vector<double>& out) {
  const int count = 2 * std::max(degree, 1);
  for (int k = 0; k <= count; ++k) {
    out.push_back(0.5 * (first + last) - 0.5 * (last - first) * std::cos(kPi * k / count));
  }
}

// The parameters from `first` to `last` at which a spline of those pieces is
// measured: `even` + 1 spread evenly, and those of add_piece_points in every
// knot span between them (mitcad#6818: a bulge 0.0002 high in one span of 40
// lay between 9, 13 and 21 points spread over the whole side, and a face
// that lay twice the widest tolerance off its torus was put on it).
std::vector<double> measured_parameters(const SplinePieces& pieces, double first, double last, int even) {
  std::vector<double> out;
  for (int k = 0; k <= even; ++k) {
    out.push_back(first + (last - first) * k / even);
  }
  if (pieces.degree > 0 && first < last) {
    std::vector<double> ends = {first, last};
    add_knots_between(pieces, first, last, ends);
    put_in_order(ends, first, last);
    for (std::size_t i = 1; i < ends.size(); ++i) {
      add_piece_points(ends[i - 1], ends[i], pieces.degree, out);
    }
    put_in_order(out, first, last);
  }
  return out;
}

// Calls `at` with the points of a face's surface (global coordinates) over
// the face's parameter bounds at which it is measured (measured_parameters
// both ways) until it returns false; whether it never did.
template <class At>
bool each_measured_point(const TopoDS_Face& face, int even, At&& at) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  const std::vector<double> us = measured_parameters(surface_pieces(surface, true), u0, u1, even);
  const std::vector<double> vs = measured_parameters(surface_pieces(surface, false), v0, v1, even);
  const BRepAdaptor_Surface own(face, false);
  for (const double u : us) {
    for (const double v : vs) {
      if (!at(own.Value(u, v))) {
        return false;
      }
    }
  }
  return true;
}

// The parameters from `first` to `last` at which an edge of a face is
// measured: `even` + 1 spread evenly, and those of add_piece_points in every
// piece of the edge, which ends at a knot of its curve, at one of its pcurve
// and where the pcurve crosses a knot line of the surface (a boundary walked
// along a spline side is one straight pcurve through all the side's spans).
std::vector<double> measured_edge_parameters(const occ::handle<Geom_Curve>& curve,
                                             const occ::handle<Geom2d_Curve>& pcurve,
                                             const occ::handle<Geom_Surface>& surface, double first, double last,
                                             int even) {
  const SplinePieces in_space = curve_pieces<Geom_TrimmedCurve, Geom_BSplineCurve, Geom_BezierCurve>(curve);
  const SplinePieces on_surface = curve_pieces<Geom2d_TrimmedCurve, Geom2d_BSplineCurve, Geom2d_BezierCurve>(pcurve);
  const SplinePieces across[2] = {surface_pieces(surface, true), surface_pieces(surface, false)};
  SplinePieces pieces;
  pieces.degree = std::max({in_space.degree, on_surface.degree, across[0].degree, across[1].degree});
  add_knots_between(in_space, first, last, pieces.knots);
  add_knots_between(on_surface, first, last, pieces.knots);
  if (across[0].degree > 0 || across[1].degree > 0) {
    const std::vector<double> looked = measured_parameters(
        on_surface.degree > 0 ? on_surface : SplinePieces{{first, last}, 1, 0.0}, first, last, even);
    for (int way = 0; way < 2; ++way) {
      const auto coordinate = [&](double t) {
        const gp_Pnt2d uv = pcurve->Value(t);
        return way == 0 ? uv.X() : uv.Y();
      };
      double before = coordinate(looked.front());
      for (std::size_t i = 1; i < looked.size(); ++i) {
        const double after = coordinate(looked[i]);
        std::vector<double> crossed;
        // (Not along a knot line, the coordinate steady but for its rounding.)
        if (std::abs(after - before) > 1e-12 * (1.0 + std::abs(before))) {
          add_knots_between(across[way], std::min(before, after), std::max(before, after), crossed);
        }
        for (const double knot : crossed) {
          double low = looked[i - 1];
          double high = before == knot ? low : looked[i];
          while (high - low > 1e-13 * (last - first)) {
            const double middle = 0.5 * (low + high);
            if (!(low < middle && middle < high)) {
              break;
            }
            if ((coordinate(middle) < knot) == (before < knot)) {
              low = middle;
            } else {
              high = middle;
            }
          }
          pieces.knots.push_back(high);
        }
        before = after;
      }
    }
  }
  return measured_parameters(pieces, first, last, even);
}

// The pcurve of `curve` (from `first` to `last`, in global coordinates) on
// `surface` when that is a cylinder, as a straight line in (u, v)
// parameterized as the curve is, through where the curve's ends lie on it:
// a helix about the cylinder's axis whose turn and rise go in proportion to
// its parameter (a coil's corner, exactly a line on the unrolled cylinder),
// or a line along the axis. Null when the surface is not a cylinder or the
// curve lies farther than `within` from the line's points on the cylinder
// at the same parameters; `deviation` is how far it lies at most (densely
// sampled, with a tenth to spare: the edge's tolerance).
occ::handle<Geom2d_Curve> line_on(const occ::handle<Geom_Curve>& curve, double first, double last,
                                  const occ::handle<Geom_Surface>& surface, double within, double& deviation) {
  const occ::handle<Geom_CylindricalSurface> cylinder = occ::down_cast<Geom_CylindricalSurface>(surface);
  if (cylinder.IsNull() || !(first < last)) {
    return occ::handle<Geom2d_Curve>();
  }
  const gp_Cylinder shape = cylinder->Cylinder();
  // The curve's u unwrapped from sample to sample (each a small part of a
  // turn from the one before).
  constexpr int kSamples = 32;
  gp_Pnt2d start;
  gp_Pnt2d end;
  double before = 0.0;
  for (int k = 0; k <= kSamples; ++k) {
    double u = 0.0;
    double v = 0.0;
    ElSLib::Parameters(shape, curve->Value(first + (last - first) * k / kSamples), u, v);
    if (k > 0) {
      u += std::round((before - u) / (2.0 * kPi)) * (2.0 * kPi);
    } else {
      start = gp_Pnt2d(u, v);
    }
    before = u;
    end = gp_Pnt2d(u, v);
  }
  NCollection_Array1<gp_Pnt2d> poles(1, 2);
  poles.SetValue(1, start);
  poles.SetValue(2, end);
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, first);
  knots.SetValue(2, last);
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities.SetValue(1, 2);
  multiplicities.SetValue(2, 2);
  const occ::handle<Geom2d_BSplineCurve> line = new Geom2d_BSplineCurve(poles, knots, multiplicities, 1);
  constexpr int kChecks = 8 * kSamples;
  double farthest = 0.0;
  for (int k = 0; k <= kChecks; ++k) {
    const double t = first + (last - first) * k / kChecks;
    const gp_Pnt2d uv = line->Value(t);
    farthest = std::max(farthest, cylinder->Value(uv.X(), uv.Y()).Distance(curve->Value(t)));
  }
  if (farthest > within) {
    return occ::handle<Geom2d_Curve>();
  }
  deviation = 1.1 * farthest;
  return occ::handle<Geom2d_Curve>(line);
}

// The parameter u on `surface` (global coordinates) of a point of `face`
// just inside it beside the copy of its seam `edge` that the edge's
// orientation in the face picks: a hundredth of the way across the face
// from that copy towards the other one, which lies a period away (a ring,
// canonical_walked, mitcad#4927). None where its pcurves or the projection
// are missing.
std::optional<gp_Pnt2d> seam_side_uv(const TopoDS_Edge& edge, const TopoDS_Face& face,
                                     const occ::handle<Geom_Surface>& surface);

std::optional<double> seam_side(const TopoDS_Edge& edge, const TopoDS_Face& face,
                                const occ::handle<Geom_Surface>& surface) {
  const std::optional<gp_Pnt2d> side = seam_side_uv(edge, face, surface);
  if (!side) {
    return std::nullopt;
  }
  return side->X();
}

// The parameters (u, v) on `surface` of that point (seam_side): for a tube's
// seam (mitcad#5958), which may run along either parameter.
std::optional<gp_Pnt2d> seam_side_uv(const TopoDS_Edge& edge, const TopoDS_Face& face,
                                     const occ::handle<Geom_Surface>& surface) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> own = BRep_Tool::CurveOnSurface(edge, face, first, last);
  double other_first = 0.0;
  double other_last = 0.0;
  const occ::handle<Geom2d_Curve> other =
      BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), face, other_first, other_last);
  TopLoc_Location location;
  const occ::handle<Geom_Surface> old = BRep_Tool::Surface(face, location);
  if (own.IsNull() || other.IsNull() || old.IsNull()) {
    return std::nullopt;
  }
  const double middle = 0.5 * (first + last);
  const gp_Pnt2d at = own->Value(middle);
  const gp_Pnt2d across = other->Value(middle);
  gp_Pnt inside = old->Value(at.X() + 0.01 * (across.X() - at.X()), at.Y() + 0.01 * (across.Y() - at.Y()));
  inside.Transform(location.Transformation());
  GeomAPI_ProjectPointOnSurf projection(inside, surface);
  if (projection.NbPoints() == 0) {
    return std::nullopt;
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  return gp_Pnt2d(u, v);
}

// The pcurve of `curve` (global coordinates, from `first` to `last`) on
// `surface` as the shape healing projects it: point by point, the
// parameters of a periodic surface followed along the curve, then
// approximated, parameterized as the curve is; none where that fails or a
// point of it lies farther than ten times `precision` from the curve's.
// For an edge whose projection by GeomProjLib gives none (mitcad#4927: an
// edge of a chamfer's piece fitted as a cone within 1e-4 had no curve on
// the cone, and the converted body did not check valid).
occ::handle<Geom2d_Curve> healed_projection(const occ::handle<Geom_Curve>& curve, double first, double last,
                                            const occ::handle<Geom_Surface>& surface, double precision) {
  try {
    OCC_CATCH_SIGNALS
    ShapeConstruct_ProjectCurveOnSurface project;
    project.Init(surface, precision);
    occ::handle<Geom_Curve> spatial = curve;
    occ::handle<Geom2d_Curve> pcurve;
    if (!project.Perform(spatial, first, last, pcurve) || pcurve.IsNull()) {
      return occ::handle<Geom2d_Curve>();
    }
    constexpr int kSamples = 16;
    for (int k = 0; k <= kSamples; ++k) {
      const double t = first + (last - first) * k / kSamples;
      const gp_Pnt2d uv = pcurve->Value(t);
      if (surface->Value(uv.X(), uv.Y()).Distance(curve->Value(t)) > 10.0 * precision) {
        return occ::handle<Geom2d_Curve>();
      }
    }
    return pcurve;
  } catch (const Standard_Failure&) {
    return occ::handle<Geom2d_Curve>();
  }
}

// The faces' and edges' new geometry; every pcurve on a changed face, and
// of a changed edge, is the projection of the edge's 3D curve, moved into
// the period of the old pcurve (or of the face's middle); with `lines` a
// pcurve on a changed face that is a cylinder is a line where it can be
// (line_on, within `lines`). A ring's seam put on its surface's own seam
// line (ring_seam) has the lines u = 0 and u = the period as its pcurves.
class Canonical : public BRepTools_Modification {
public:
  struct Face {
    occ::handle<Geom_Surface> surface; // in the face's local frame, normal the old one's way
    gp_Pnt2d middle; // the face's middle on the new surface
    double exact = kExact; // within how far the face's own surface lies on it
    // A ring (a face closed round the surface's axis on its one seam,
    // ring_placed): the surface's seam runs along the face's, and each of
    // the seam's two pcurves lies on the side of the period where the face
    // lies next to it (seam_side).
    bool ring = false;
    // (mitcad#5958) A tube's side (exact_surfaces' Around): closed on its
    // one seam round the surface's u or v, `window` that parameter on the
    // seam. Each of the seam's two pcurves lies on the side of the period
    // where the face lies next to it (seam_side_uv), the face's other
    // pcurves in the period from `window` on.
    Around around = Around::None;
    double window = 0.0;
  };
  struct Edge {
    occ::handle<Geom_Curve> curve; // in global coordinates
    double first = 0.0;
    double last = 0.0;
    // A ring's seam on the iso line u = 0 of its face's new surface
    // (ring_seam): at the edge's parameter t the surface's v is
    // v0 + dv * t (dv 1 or -1).
    bool seam_line = false;
    double v0 = 0.0;
    double dv = 1.0;
    // (mitcad#5958) A tube's seam on the iso line of its face's new surface
    // through it (tube_seam): u = `iso` (the face Around U), the surface's v
    // then v0 + dv * t, or v = `iso` (Around V), its u then v0 + dv * t.
    bool iso_seam = false;
    double iso = 0.0;
  };
  ShapeData<Face> faces;
  ShapeData<Edge> edges;
  double lines = 0.0;

  bool NewSurface(const TopoDS_Face& F, occ::handle<Geom_Surface>& S, TopLoc_Location& L, double& Tol,
                  bool& RevWires, bool& RevFace) override {
    const Face* face = faces.Seek(F);
    if (face == nullptr) {
      return false;
    }
    BRep_Tool::Surface(F, L);
    S = face->surface;
    Tol = std::max(BRep_Tool::Tolerance(F), kExact);
    RevWires = false;
    RevFace = false;
    return true;
  }

  bool NewCurve(const TopoDS_Edge& E, occ::handle<Geom_Curve>& C, TopLoc_Location& L, double& Tol) override {
    const Edge* edge = edges.Seek(E);
    if (edge == nullptr) {
      return false;
    }
    C = edge->curve;
    L = TopLoc_Location();
    Tol = std::max(BRep_Tool::Tolerance(E), kExact);
    return true;
  }

  bool NewPoint(const TopoDS_Vertex&, gp_Pnt&, double&) override { return false; }

  bool NewCurve2d(const TopoDS_Edge& E, const TopoDS_Face& F, const TopoDS_Edge&, const TopoDS_Face&,
                  occ::handle<Geom2d_Curve>& C, double& Tol) override {
    const Face* face = faces.Seek(F);
    const Edge* edge = edges.Seek(E);
    if (face == nullptr && edge == nullptr) {
      return false;
    }
    occ::handle<Geom_Curve> curve;
    double first = 0.0;
    double last = 0.0;
    if (edge != nullptr) {
      curve = edge->curve;
      first = edge->first;
      last = edge->last;
    } else {
      TopLoc_Location location;
      curve = BRep_Tool::Curve(E, location, first, last);
      if (curve.IsNull()) {
        return false;
      }
      curve = occ::down_cast<Geom_Curve>(curve->Transformed(location.Transformation()));
    }
    TopLoc_Location location;
    occ::handle<Geom_Surface> surface = BRep_Tool::Surface(F, location);
    if (face != nullptr) {
      surface = face->surface;
    }
    surface = occ::down_cast<Geom_Surface>(surface->Transformed(location.Transformation()));
    double tolerance = kExact;
    C.Nullify();
    if (face != nullptr && edge != nullptr && edge->seam_line && face->ring && BRep_Tool::IsClosed(E, F)) {
      // (Exactly the surface's seam line; the period below puts each copy
      // where the face lies beside it.)
      C = new Geom2d_Line(gp_Pnt2d(0.0, edge->v0), gp_Dir2d(0.0, edge->dv));
    }
    if (face != nullptr && edge != nullptr && edge->iso_seam && face->around != Around::None &&
        BRep_Tool::IsClosed(E, F)) {
      // (mitcad#5958) Exactly the iso line; the period below puts each copy
      // where the face lies beside it.
      C = face->around == Around::U ? new Geom2d_Line(gp_Pnt2d(edge->iso, edge->v0), gp_Dir2d(0.0, edge->dv))
                                    : new Geom2d_Line(gp_Pnt2d(edge->v0, edge->iso), gp_Dir2d(edge->dv, 0.0));
    }
    if (C.IsNull() && face != nullptr && lines > 0.0) {
      C = line_on(curve, first, last, surface, lines, tolerance);
    }
    if (C.IsNull()) {
      tolerance = kExact;
      C = GeomProjLib::Curve2d(curve, first, last, surface, tolerance);
    }
    if (C.IsNull() && face != nullptr) {
      tolerance = std::max(face->exact, kExact);
      C = healed_projection(curve, first, last, surface, tolerance);
    }
    if (C.IsNull()) {
      return false;
    }
    // Into the period where the face's other pcurves lie.
    gp_Pnt2d reference;
    if (face != nullptr) {
      reference = face->middle;
      if (face->ring && BRep_Tool::IsClosed(E, F)) {
        // (Projected, both copies of a ring's seam come out on one line;
        // each goes where the face lies beside it.)
        const std::optional<double> side = seam_side(E, F, surface);
        if (!side) {
          return false;
        }
        reference.SetX(*side);
      }
      if (face->around != Around::None) {
        // (mitcad#5958) A tube's pcurves in the period from its seam on:
        // each copy of the seam where the face lies beside it, the others
        // half a period on.
        const bool in_u = face->around == Around::U;
        const double period = in_u ? surface->UPeriod() : surface->VPeriod();
        double at = face->window + 0.5 * period;
        if (BRep_Tool::IsClosed(E, F)) {
          const std::optional<gp_Pnt2d> side = seam_side_uv(E, F, surface);
          if (!side) {
            return false;
          }
          const double off = (in_u ? side->X() : side->Y()) - face->window;
          at = face->window + off - std::floor(off / period) * period;
        }
        if (in_u) {
          reference.SetX(at);
        } else {
          reference.SetY(at);
        }
      }
    } else {
      double f = 0.0;
      double l = 0.0;
      const occ::handle<Geom2d_Curve> old = BRep_Tool::CurveOnSurface(E, F, f, l);
      if (old.IsNull()) {
        return false;
      }
      reference = old->Value((f + l) / 2);
    }
    const gp_Pnt2d middle = C->Value((first + last) / 2);
    gp_Vec2d shift(0.0, 0.0);
    if (surface->IsUPeriodic()) {
      shift.SetX(-std::round((middle.X() - reference.X()) / surface->UPeriod()) * surface->UPeriod());
    }
    if (surface->IsVPeriodic()) {
      shift.SetY(-std::round((middle.Y() - reference.Y()) / surface->VPeriod()) * surface->VPeriod());
    }
    if (shift.Magnitude() > 0.0) {
      C->Translate(shift);
    }
    Tol = std::max({BRep_Tool::Tolerance(E), tolerance, kExact});
    return true;
  }

  bool NewParameter(const TopoDS_Vertex& V, const TopoDS_Edge& E, double& P, double& Tol) override {
    const Edge* edge = edges.Seek(E);
    if (edge == nullptr) {
      return false;
    }
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(E, first, last);
    if (first.IsSame(last)) {
      // (A closed edge, a circle round the whole turn: its vertex's
      // orientation in the edge taken forward says which end, as
      // BRep_Tool::Parameter reads it; the modifier gives the vertex as it
      // comes in the edge as oriented.)
      TopAbs_Orientation end = V.Orientation();
      if (E.Orientation() == TopAbs_REVERSED) {
        end = TopAbs::Reverse(end);
      }
      P = end == TopAbs_REVERSED ? edge->last : edge->first;
    } else {
      P = V.IsSame(first) ? edge->first : edge->last;
    }
    Tol = std::max(BRep_Tool::Tolerance(V), kExact);
    return true;
  }

  GeomAbs_Shape Continuity(const TopoDS_Edge& E, const TopoDS_Face& F1, const TopoDS_Face& F2, const TopoDS_Edge&,
                           const TopoDS_Face&, const TopoDS_Face&) override {
    return BRep_Tool::Continuity(E, F1, F2);
  }
};

// The angle of `point` about the axis of `revolved` as its parameter u
// counts it (in its frame, which a reversed u makes left-handed); none on
// the axis.
std::optional<double> turn_of(const occ::handle<Geom_ElementarySurface>& revolved, const gp_Pnt& point) {
  const gp_Ax3& frame = revolved->Position();
  const gp_Vec to(frame.Location(), point);
  const double x = to.Dot(gp_Vec(frame.XDirection()));
  const double y = to.Dot(gp_Vec(frame.YDirection()));
  if (std::hypot(x, y) < 1e-9) {
    return std::nullopt;
  }
  return std::atan2(y, x);
}

// The middle of the turn about the axis of `revolved` (the face's local
// frame) that `face` covers, as its parameter u counts it: each edge's
// points' angles followed along the edge into one run, the runs joined
// round the circle, and the middle of what they cover opposite the middle
// of the widest stretch they leave free (a face of a surface of revolution
// that holds no point of the axis covers the angles its edges cover).
// None, with `whole` set, where they cover the whole turn; none where no
// point of an edge lies off the axis.
std::optional<double> covered_middle(const TopoDS_Face& face, const occ::handle<Geom_ElementarySurface>& revolved,
                                     bool& whole) {
  whole = false;
  TopLoc_Location location;
  BRep_Tool::Surface(face, location);
  const gp_Trsf to_local = location.Transformation().Inverted();
  constexpr double kTurn = 2.0 * kPi;
  constexpr int kSamples = 32;
  std::vector<std::pair<double, double>> runs;
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    std::optional<double> previous;
    double low = 0.0;
    double high = 0.0;
    for (int k = 0; k <= kSamples; ++k) {
      const std::optional<double> angle =
          turn_of(revolved, curve.Value(first + (last - first) * k / kSamples).Transformed(to_local));
      if (!angle) {
        continue;
      }
      const double a = previous ? *previous + std::remainder(*angle - *previous, kTurn) : *angle;
      low = previous ? std::min(low, a) : a;
      high = previous ? std::max(high, a) : a;
      previous = a;
    }
    if (previous) {
      if (high - low >= kTurn) {
        whole = true;
        return std::nullopt;
      }
      runs.emplace_back(low, high);
    }
  }
  if (runs.empty()) {
    return std::nullopt;
  }
  // Every run started within one turn from the first run's start; a run
  // past that turn's end covers its start again.
  const double start = runs.front().first;
  std::vector<std::pair<double, double>> round;
  for (const std::pair<double, double>& run : runs) {
    const double shift = std::floor((run.first - start) / kTurn) * kTurn;
    round.emplace_back(run.first - shift, run.second - shift);
    if (run.second - shift > start + kTurn) {
      round.emplace_back(start, run.second - shift - kTurn);
    }
  }
  std::sort(round.begin(), round.end());
  double end = round.front().second;
  double widest = 0.0;
  double free_middle = 0.0;
  const auto stretch = [&](double from, double to) {
    if (to - from > widest) {
      widest = to - from;
      free_middle = 0.5 * (from + to);
    }
  };
  for (std::size_t i = 1; i < round.size(); ++i) {
    if (round[i].first > end) {
      stretch(end, round[i].first);
    }
    end = std::max(end, round[i].second);
  }
  if (end < start + kTurn) {
    stretch(end, start + kTurn);
  }
  if (!(widest > 0.0)) {
    whole = true;
    return std::nullopt;
  }
  return free_middle + kPi;
}

// `analytic` (in the face's local frame) as the new surface of `face`,
// whose own surface is `surface`: its normal turned the old one's way, and
// with `seam_away` a surface closed round its axis (a cylinder, cone,
// sphere or torus) turned about that axis so that its seam lies opposite
// the face's middle (mitcad#1849). None when the face's middle lies farther
// than ten times `exact` from it.
std::optional<Canonical::Face> placed(const TopoDS_Face& face, const occ::handle<Geom_Surface>& surface,
                                      occ::handle<Geom_Surface> analytic, double exact, bool seam_away) {
  // Which way the new surface's normal points, at the face's middle.
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  gp_Pnt point;
  gp_Vec du;
  gp_Vec dv;
  surface->D1((u0 + u1) / 2, (v0 + v1) / 2, point, du, dv);
  const gp_Vec normal = du.Crossed(dv);
  GeomAPI_ProjectPointOnSurf projection(point, analytic);
  if (projection.NbPoints() == 0 || projection.LowerDistance() > exact * 10) {
    return std::nullopt;
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  gp_Pnt on;
  analytic->D1(u, v, on, du, dv);
  const gp_Vec analytic_normal = du.Crossed(dv);
  if (normal.Magnitude() < 1e-12 || analytic_normal.Magnitude() < 1e-12) {
    return std::nullopt;
  }
  // The new surface's normal the old one's way (the face keeps its
  // orientation in the shell).
  if (normal.Dot(analytic_normal) < 0.0) {
    analytic->UReverse();
    GeomAPI_ProjectPointOnSurf again(point, analytic);
    if (again.NbPoints() == 0) {
      return std::nullopt;
    }
    again.LowerDistanceParameters(u, v);
  }
  // The seam opposite the face's middle (u = pi there), so that it runs
  // through no face or region built on the surface near the face: the
  // regions past a narrow face are bounded by the surface with its own seam
  // (cutouts.cpp side_of), mitcad#1849. Turned the way that brings the
  // middle there (a left-handed frame counts the other way). The middle is
  // that of the turn the face's edges cover (covered_middle): a face round
  // most of the turn (a rounding all round a rim but for a notch, round a
  // loop of edges) has its parameters' middle off the middle of its turn,
  // and the seam there ran through the face, an edge beside the notch then
  // placed a turn away (mitcad#4927). A face whose edges cover the whole
  // turn has no place for the seam: none.
  if (seam_away && analytic->IsUPeriodic()) {
    const occ::handle<Geom_ElementarySurface> revolved = occ::down_cast<Geom_ElementarySurface>(analytic);
    const double period = analytic->UPeriod();
    const auto off_pi = [&](double at) {
      const double d = std::remainder(at - kPi, period);
      return std::abs(d);
    };
    // The point that goes to u = pi: the covered turn's middle at the face
    // middle's v, else the face's middle.
    gp_Pnt middle = point;
    double at = u;
    bool by_edges = false;
    if (!revolved.IsNull()) {
      bool whole = false;
      if (const std::optional<double> covered = covered_middle(face, revolved, whole)) {
        at = *covered;
        middle = analytic->Value(at, v);
        by_edges = true;
      } else if (whole) {
        return std::nullopt;
      }
    }
    if (!revolved.IsNull() && off_pi(at) > 1e-9) {
      const gp_Ax1 axis = revolved->Axis();
      double turn = at - kPi;
      for (int attempt = 0; attempt < 2; ++attempt) {
        const occ::handle<Geom_Surface> turned = occ::down_cast<Geom_Surface>(analytic->Rotated(axis, turn));
        if (turned.IsNull()) {
          break;
        }
        GeomAPI_ProjectPointOnSurf projected(middle, turned);
        if (projected.NbPoints() == 0 || projected.LowerDistance() > exact * 10) {
          break;
        }
        double tu = 0.0;
        double tv = 0.0;
        projected.LowerDistanceParameters(tu, tv);
        if (off_pi(tu) < 1e-6) {
          analytic = turned;
          at = tu;
          if (!by_edges) {
            v = tv;
          }
          break;
        }
        turn = -turn;
      }
    }
    if (by_edges) {
      // (The face middle's v on the surface as turned; u the covered
      // turn's middle, where every edge lies within half a turn.)
      GeomAPI_ProjectPointOnSurf projected(point, analytic);
      if (projected.NbPoints() == 0) {
        return std::nullopt;
      }
      double pu = 0.0;
      projected.LowerDistanceParameters(pu, v);
    }
    u = at;
  }
  Canonical::Face out;
  out.surface = analytic;
  out.middle = gp_Pnt2d(u, v);
  return out;
}

// How many edges of `face` are closed on it (seams), and the first of them.
int seams_of(const TopoDS_Face& face, TopoDS_Edge& seam) {
  int count = 0;
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
    if (!BRep_Tool::IsClosed(edge, face) || (!seam.IsNull() && seam.IsSame(edge))) {
      continue;
    }
    if (seam.IsNull()) {
      seam = edge;
    }
    ++count;
  }
  return count;
}

// `analytic` (in the face's local frame) as the new surface of a ring: a
// face closed round the axis of `analytic` (a cylinder, cone, sphere or
// torus) on its one seam `seam`, a rounding or bevel all round a circle
// that the kernel walked as one periodic B-spline (mitcad#4927). Its normal
// turned the old one's way as `placed` turns it, then turned about its axis
// so that its own seam (u = 0) runs along the face's: every point of the
// face's seam lies within ten times `exact` of the surface's seam line, and
// the face's middle is half a turn from it. None where the face's seam does
// not run along that line (a face closed the other way round).
std::optional<Canonical::Face> ring_placed(const TopoDS_Face& face, const TopoDS_Edge& seam,
                                           const occ::handle<Geom_Surface>& surface,
                                           const occ::handle<Geom_Surface>& analytic, double exact) {
  std::optional<Canonical::Face> out = placed(face, surface, analytic, exact, false);
  if (!out || !out->surface->IsUPeriodic()) {
    return std::nullopt;
  }
  const occ::handle<Geom_ElementarySurface> revolved = occ::down_cast<Geom_ElementarySurface>(out->surface);
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(seam, face, first, last);
  if (revolved.IsNull() || pcurve.IsNull() || !(first < last)) {
    return std::nullopt;
  }
  // The seam's points on the face's own surface (its local frame).
  constexpr int kSamples = 8;
  std::vector<gp_Pnt> points;
  for (int k = 0; k <= kSamples; ++k) {
    const gp_Pnt2d uv = pcurve->Value(first + (last - first) * k / kSamples);
    points.push_back(surface->Value(uv.X(), uv.Y()));
  }
  const auto parameters = [](const occ::handle<Geom_Surface>& on, const gp_Pnt& point, double& u, double& v) {
    GeomAPI_ProjectPointOnSurf projection(point, on);
    if (projection.NbPoints() == 0) {
      return false;
    }
    projection.LowerDistanceParameters(u, v);
    return true;
  };
  const double period = out->surface->UPeriod();
  const auto off_zero = [period](double at) { return std::abs(std::remainder(at, period)); };
  const gp_Pnt& on_seam = points[kSamples / 2];
  double u = 0.0;
  double v = 0.0;
  if (!parameters(out->surface, on_seam, u, v)) {
    return std::nullopt;
  }
  occ::handle<Geom_Surface> turned = out->surface;
  if (off_zero(u) > 1e-9) {
    // Turned the way that brings the seam's point to u = 0 (a left-handed
    // frame counts the other way).
    turned.Nullify();
    for (const double turn : {u, -u}) {
      const occ::handle<Geom_Surface> candidate =
          occ::down_cast<Geom_Surface>(out->surface->Rotated(revolved->Axis(), turn));
      double tu = 0.0;
      double tv = 0.0;
      if (!candidate.IsNull() && parameters(candidate, on_seam, tu, tv) && off_zero(tu) < 1e-6) {
        turned = candidate;
        break;
      }
    }
    if (turned.IsNull()) {
      return std::nullopt;
    }
  }
  for (const gp_Pnt& point : points) {
    double tu = 0.0;
    double tv = 0.0;
    if (!parameters(turned, point, tu, tv) || turned->Value(0.0, tv).Distance(point) > 10.0 * exact) {
      return std::nullopt;
    }
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  double mu = 0.0;
  double mv = 0.0;
  if (!parameters(turned, surface->Value(0.5 * (u0 + u1), 0.5 * (v0 + v1)), mu, mv)) {
    return std::nullopt;
  }
  out->surface = turned;
  out->middle = gp_Pnt2d(0.5 * period, mv);
  out->ring = true;
  return out;
}

// The analytic surface of a B-spline face, or none. With `seam_away` a
// surface closed round its axis (a cylinder, cone, sphere or torus) is
// turned about that axis so that its seam lies opposite the face's middle
// (mitcad#1849).
std::optional<Canonical::Face> analytic_face(const TopoDS_Face& face, double exact, bool seam_away) {
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    if (BRep_Tool::IsClosed(TopoDS::Edge(edges.Current()), face)) {
      return std::nullopt;
    }
  }
  TopLoc_Location location;
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  if (surface.IsNull()) {
    return std::nullopt;
  }
  if (surface->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
    surface = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)->BasisSurface();
  }
  // (Shared with surface_type.cpp, mitcad#5960.)
  const occ::handle<Geom_Surface> analytic = spline_analytic(surface, exact);
  if (analytic.IsNull()) {
    return std::nullopt;
  }
  std::optional<Canonical::Face> out = placed(face, surface, analytic, exact, seam_away);
  if (out) {
    out->exact = exact;
  }
  return out;
}

// The directions from `centre` to points of `face` (global coordinates): a
// grid over its parameter bounds and points along its edges.
std::vector<gp_Vec> directions_to(const TopoDS_Face& face, const gp_Pnt& centre) {
  std::vector<gp_Vec> out;
  const auto add = [&](const gp_Pnt& point) {
    const gp_Vec to(centre, point);
    if (to.Magnitude() > Precision::Confusion()) {
      out.push_back(to.Normalized());
    }
  };
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface own(face, false);
  constexpr int kGrid = 16;
  for (int i = 0; i <= kGrid; ++i) {
    for (int j = 0; j <= kGrid; ++j) {
      add(own.Value(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid));
    }
  }
  constexpr int kAlong = 32;
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    for (int k = 0; k <= kAlong; ++k) {
      add(curve.Value(first + (last - first) * k / kAlong));
    }
  }
  return out;
}

// How far the nearer pole of the sphere through `centre` about `axis` lies
// from `face`, as the angle seen from the centre: the smallest between the
// axis (either way) and the directions to the face's points (directions_to).
double pole_clearance(const std::vector<gp_Vec>& towards, const gp_Dir& axis) {
  const gp_Vec along(axis);
  double nearest = kPi / 2.0;
  for (const gp_Vec& to : towards) {
    nearest = std::min(nearest, std::acos(std::min(1.0, std::abs(to.Dot(along)))));
  }
  return nearest;
}

// How far `point` lies from `face` (its bounded surface, global coordinates);
// infinite where that cannot be measured.
double distance_to_face(const gp_Pnt& point, const TopoDS_Face& face) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), face);
  if (!distance.IsDone() || distance.NbSolution() == 0) {
    return Precision::Infinite();
  }
  return distance.Value();
}

// A walked face taken as a sphere (global coordinates), about an axis that
// keeps its poles off the face. Every line through a sphere's centre is an
// axis of it, but the axis a fit takes is the axis of a face beside it
// (revolution_on_axis), and its poles are where the sphere's (u, v) fold:
// an edge through a pole has no pcurve on it (its u jumps half a turn
// there), a vertex at one leaves the face's wire open in (u, v). A full
// round's corner over an earlier full round of the same radius is a
// quarter sphere between a cylinder of each; about either cylinder's axis
// a pole lies in the middle of the other's edge, and the converted body
// did not check valid (mitcad#5099). Where a pole lies on the face or
// within a twentieth of the radius of it, the sphere is turned about its
// centre: its axis square to the direction of the face's middle, the way
// that keeps the nearer pole farthest from the face's points.
occ::handle<Geom_Surface> poles_off(const TopoDS_Face& face, const occ::handle<Geom_Surface>& surface) {
  const occ::handle<Geom_SphericalSurface> sphere = occ::down_cast<Geom_SphericalSurface>(surface);
  if (sphere.IsNull()) {
    return surface;
  }
  const gp_Pnt centre = sphere->Location();
  const double radius = sphere->Radius();
  const gp_Dir own = sphere->Axis().Direction();
  constexpr double kNear = 0.05;
  const double off = std::min(distance_to_face(centre.Translated(gp_Vec(own) * radius), face),
                              distance_to_face(centre.Translated(gp_Vec(own) * -radius), face));
  if (off > kNear * radius) {
    return surface;
  }
  const std::vector<gp_Vec> towards = directions_to(face, centre);
  gp_Vec middle(0.0, 0.0, 0.0);
  for (const gp_Vec& to : towards) {
    middle += to;
  }
  if (towards.empty() || middle.Magnitude() < 1e-6 * static_cast<double>(towards.size())) {
    return surface;
  }
  const gp_Ax2 frame(centre, gp_Dir(middle));
  const gp_Vec x(frame.XDirection());
  const gp_Vec y(frame.YDirection());
  gp_Dir best = own;
  double clearest = pole_clearance(towards, own);
  bool turned = false;
  constexpr int kTurns = 36;
  for (int k = 0; k < kTurns; ++k) {
    const double angle = kPi * k / kTurns;
    const gp_Dir axis(x * std::cos(angle) + y * std::sin(angle));
    const double clearance = pole_clearance(towards, axis);
    if (clearance > clearest + 1e-9) {
      best = axis;
      clearest = clearance;
      turned = true;
    }
  }
  if (walked_trace_on()) {
    int degenerated = 0;
    for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
      degenerated += BRep_Tool::Degenerated(TopoDS::Edge(edges.Current())) ? 1 : 0;
    }
    std::fprintf(stderr,
                 "dressup-trace: walked sphere of radius %.6f about (%.4f, %.4f, %.4f), %d degenerated edges: "
                 "its pole %.3g from the face about (%.4f, %.4f, %.4f); %s (%.4f, %.4f, %.4f), the poles %.3g rad "
                 "clear of the face\n",
                 radius, centre.X(), centre.Y(), centre.Z(), degenerated, off, own.X(), own.Y(), own.Z(),
                 turned ? "turned about" : "left about", best.X(), best.Y(), best.Z(), clearest);
  }
  if (!turned) {
    return surface;
  }
  return occ::handle<Geom_Surface>(new Geom_SphericalSurface(gp_Ax3(centre, best), radius));
}

// The analytic surface of a walked B-spline face (canonical_walked): the
// one within 1e-7 as analytic_face gives it, else the surface of revolution
// about one of `axes` (the axes of the faces beside it) that it lies on
// nearest (revolution_on_axis), within the smallest of kWalked that holds
// it; none when none lies within the largest. (OCCT's recognition builds a
// torus from three of the surface's circles a third of the face apart, so
// an approximation's deviation of a few 1e-5 in one of them tilts or moves
// the torus by more than the tolerance; a fit of all the face's points in
// the meridian of a known axis is not thrown off so.) Else the cylinder
// along one of those axes or a straight edge of the face that it lies on
// nearest (cylinder_along: a rounding of a straight edge between two
// cylinders side by side, mitcad#4927). A new cylinder, cone, sphere or
// torus has its seam opposite the face's middle, a sphere its poles off the
// face (poles_off, mitcad#5099); a ring (a face closed round the axis on its
// one seam, mitcad#4927) has the surface's seam along its own (ring_placed).
// With `why` (the trace) a face it leaves says there why.
std::optional<Canonical::Face> walked_face(const TopoDS_Face& face, const std::vector<gp_Ax1>& axes,
                                           std::string* why) {
  TopoDS_Edge seam;
  const int seams = seams_of(face, seam);
  if (seams == 0) {
    if (std::optional<Canonical::Face> exact = analytic_face(face, kExact, false)) {
      return exact;
    }
  }
  TopLoc_Location location;
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  if (surface.IsNull()) {
    return std::nullopt;
  }
  if (surface->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
    surface = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)->BasisSurface();
  }
  if (!spline_surface(surface)) {
    return std::nullopt;
  }
  if (seams > 1) {
    if (why != nullptr) {
      *why = "it is closed on more than one seam";
    }
    return std::nullopt;
  }
  // The directions of those axes and of the face's straight edges, each
  // once, for a cylinder along them.
  std::vector<gp_Dir> directions;
  const auto add_direction = [&directions](const gp_Dir& direction) {
    if (std::none_of(directions.begin(), directions.end(),
                     [&](const gp_Dir& known) { return known.IsParallel(direction, 1e-9); })) {
      directions.push_back(direction);
    }
  };
  for (const gp_Ax1& axis : axes) {
    add_direction(axis.Direction());
  }
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
    if (!BRep_Tool::Degenerated(edge)) {
      const BRepAdaptor_Curve curve(edge);
      if (curve.GetType() == GeomAbs_Line) {
        add_direction(curve.Line().Direction());
      }
    }
  }
  constexpr double kWidest = kWalked[sizeof(kWalked) / sizeof(kWalked[0]) - 1];
  // The surface it lies on nearest within `widest` (and how near).
  const auto nearest_within = [&](double widest, double& nearest) {
    occ::handle<Geom_Surface> best;
    nearest = widest;
    for (const gp_Ax1& axis : axes) {
      double deviation = 0.0;
      const occ::handle<Geom_Surface> revolved = revolution_on_axis(face, axis, widest, &deviation);
      if (!revolved.IsNull() && deviation <= nearest) {
        best = revolved;
        nearest = deviation;
      }
    }
    for (const gp_Dir& direction : directions) {
      double deviation = 0.0;
      const occ::handle<Geom_Surface> along = cylinder_along(face, direction, widest, &deviation);
      if (!along.IsNull() && deviation < nearest) {
        best = along;
        nearest = deviation;
      }
    }
    return best;
  };
  double nearest = kWidest;
  occ::handle<Geom_Surface> best = nearest_within(kWidest, nearest);
  if (best.IsNull()) {
    if (why != nullptr) {
      if (directions.empty()) {
        *why = "no cylinder, cone or torus beside it gives an axis, and none of its edges is straight";
      } else {
        // (How near the nearest lies, for the trace alone.)
        constexpr double kLooked = 1e-2;
        double off = kLooked;
        const occ::handle<Geom_Surface> nearer = nearest_within(kLooked, off);
        char text[256];
        std::snprintf(text, sizeof(text),
                      "it lies on no surface about the %zu axes and %zu directions beside it within %g; %s%s%.3g",
                      axes.size(), directions.size(), kWidest, nearer.IsNull() ? "none within " : "the nearest a ",
                      nearer.IsNull() ? "" : (std::string(nearer->DynamicType()->Name()) + " ").c_str(),
                      nearer.IsNull() ? kLooked : off);
        *why = text;
      }
    }
    return std::nullopt;
  }
  if (seam.IsNull()) {
    best = poles_off(face, best);
  }
  double within = kWidest;
  for (const double step : kWalked) {
    if (nearest <= step) {
      within = step;
      break;
    }
  }
  occ::handle<Geom_Surface> local = best;
  if (!location.IsIdentity()) {
    local = occ::down_cast<Geom_Surface>(best->Transformed(location.Transformation().Inverted()));
  }
  std::optional<Canonical::Face> out =
      seam.IsNull() ? placed(face, surface, local, within, true) : ring_placed(face, seam, surface, local, within);
  if (out) {
    out->exact = within;
  } else if (why != nullptr) {
    *why = std::string("its ") + local->DynamicType()->Name() + " within " + std::to_string(within) +
           (seam.IsNull() ? " did not take the face's middle" : " has no seam line along the face's seam");
  }
  return out;
}

// Least squares of a circle in a plane through points (x, y): the centre
// (a, b) and radius r of the circle nearest them (the algebraic fit, then
// a few steps of the geometric one), and how far the farthest point lies
// off it. False where the points do not fix a circle.
bool fit_circle(const std::vector<double>& xs, const std::vector<double>& ys, double& a, double& b, double& r,
                double& farthest) {
  const std::size_t n = xs.size();
  if (n < 3) {
    return false;
  }
  double mx = 0.0;
  double my = 0.0;
  for (std::size_t i = 0; i < n; ++i) {
    mx += xs[i];
    my += ys[i];
  }
  mx /= static_cast<double>(n);
  my /= static_cast<double>(n);
  // Solves the 3 x 3 system m p = v (Cramer's rule); false where singular.
  const auto solve3 = [](const double m[3][3], const double v[3], double p[3]) {
    const auto det = [](const double q[3][3]) {
      return q[0][0] * (q[1][1] * q[2][2] - q[1][2] * q[2][1]) - q[0][1] * (q[1][0] * q[2][2] - q[1][2] * q[2][0]) +
             q[0][2] * (q[1][0] * q[2][1] - q[1][1] * q[2][0]);
    };
    const double d = det(m);
    if (!(std::abs(d) > 1e-300)) {
      return false;
    }
    for (int k = 0; k < 3; ++k) {
      double q[3][3];
      for (int i = 0; i < 3; ++i) {
        for (int j = 0; j < 3; ++j) {
          q[i][j] = j == k ? v[i] : m[i][j];
        }
      }
      p[k] = det(q) / d;
    }
    return true;
  };
  // x^2 + y^2 + D x + E y + F = 0 about the points' middle.
  double m[3][3] = {{0.0, 0.0, 0.0}, {0.0, 0.0, 0.0}, {0.0, 0.0, 0.0}};
  double v[3] = {0.0, 0.0, 0.0};
  for (std::size_t i = 0; i < n; ++i) {
    const double x = xs[i] - mx;
    const double y = ys[i] - my;
    const double row[3] = {x, y, 1.0};
    const double rhs = -(x * x + y * y);
    for (int j = 0; j < 3; ++j) {
      for (int k = 0; k < 3; ++k) {
        m[j][k] += row[j] * row[k];
      }
      v[j] += row[j] * rhs;
    }
  }
  double p[3] = {0.0, 0.0, 0.0};
  if (!solve3(m, v, p)) {
    return false;
  }
  double ca = -p[0] / 2.0;
  double cb = -p[1] / 2.0;
  const double rr = ca * ca + cb * cb - p[2];
  if (!(rr > 0.0)) {
    return false;
  }
  double cr = std::sqrt(rr);
  // The geometric fit from there (Gauss-Newton on the distances).
  for (int step = 0; step < 8; ++step) {
    double g[3][3] = {{0.0, 0.0, 0.0}, {0.0, 0.0, 0.0}, {0.0, 0.0, 0.0}};
    double h[3] = {0.0, 0.0, 0.0};
    for (std::size_t i = 0; i < n; ++i) {
      const double dx = xs[i] - mx - ca;
      const double dy = ys[i] - my - cb;
      const double d = std::hypot(dx, dy);
      if (!(d > 0.0)) {
        return false;
      }
      const double jac[3] = {-dx / d, -dy / d, -1.0};
      const double res = d - cr;
      for (int j = 0; j < 3; ++j) {
        for (int k = 0; k < 3; ++k) {
          g[j][k] += jac[j] * jac[k];
        }
        h[j] -= jac[j] * res;
      }
    }
    double delta[3] = {0.0, 0.0, 0.0};
    if (!solve3(g, h, delta)) {
      break;
    }
    ca += delta[0];
    cb += delta[1];
    cr += delta[2];
    if (std::abs(delta[0]) + std::abs(delta[1]) + std::abs(delta[2]) < 1e-15 * (1.0 + cr)) {
      break;
    }
  }
  farthest = 0.0;
  for (std::size_t i = 0; i < n; ++i) {
    farthest = std::max(farthest, std::abs(std::hypot(xs[i] - mx - ca, ys[i] - my - cb) - cr));
  }
  a = ca + mx;
  b = cb + my;
  r = cr;
  return cr > 0.0;
}

// Total least squares of a line through points (x, y): a point on it (the
// points' middle), its direction, and how far the farthest point lies off
// it.
void fit_line(const std::vector<double>& xs, const std::vector<double>& ys, double& mx, double& my, double& dx,
              double& dy, double& farthest) {
  const std::size_t n = xs.size();
  mx = 0.0;
  my = 0.0;
  for (std::size_t i = 0; i < n; ++i) {
    mx += xs[i];
    my += ys[i];
  }
  mx /= static_cast<double>(std::max<std::size_t>(n, 1));
  my /= static_cast<double>(std::max<std::size_t>(n, 1));
  double sxx = 0.0;
  double syy = 0.0;
  double sxy = 0.0;
  for (std::size_t i = 0; i < n; ++i) {
    sxx += (xs[i] - mx) * (xs[i] - mx);
    syy += (ys[i] - my) * (ys[i] - my);
    sxy += (xs[i] - mx) * (ys[i] - my);
  }
  const double angle = 0.5 * std::atan2(2.0 * sxy, sxx - syy);
  dx = std::cos(angle);
  dy = std::sin(angle);
  farthest = 0.0;
  for (std::size_t i = 0; i < n; ++i) {
    farthest = std::max(farthest, std::abs(-(xs[i] - mx) * dy + (ys[i] - my) * dx));
  }
}

// The axes of the cylinders, cones and tori among `faces` (each once).
void add_axes(const NCollection_List<TopoDS_Shape>& faces, const TopoDS_Shape& except, std::vector<gp_Ax1>& axes) {
  for (const TopoDS_Shape& other : faces) {
    if (other.IsSame(except)) {
      continue;
    }
    const BRepAdaptor_Surface surface(TopoDS::Face(other), false);
    gp_Ax1 axis;
    switch (surface.GetType()) {
    case GeomAbs_Cylinder:
      axis = surface.Cylinder().Axis();
      break;
    case GeomAbs_Cone:
      axis = surface.Cone().Axis();
      break;
    case GeomAbs_Torus:
      axis = surface.Torus().Axis();
      break;
    default:
      continue;
    }
    const bool known = std::any_of(axes.begin(), axes.end(), [&](const gp_Ax1& a) {
      return a.IsCoaxial(axis, 1e-9, Precision::Confusion()) || a.IsCoaxial(axis.Reversed(), 1e-9, Precision::Confusion());
    });
    if (!known) {
      axes.push_back(axis);
    }
  }
}

// Whether the surface of `face` lies within `within` of `surface` (global
// coordinates) over the face: a grid over its parameter bounds, with points
// in every knot span of a spline (each_measured_point).
bool lies_on(const TopoDS_Face& face, const occ::handle<Geom_Surface>& surface, double within) {
  constexpr int kGrid = 8;
  GeomAPI_ProjectPointOnSurf projection;
  bool given = false;
  return each_measured_point(face, kGrid, [&](const gp_Pnt& point) {
    if (given) {
      projection.Perform(point);
    } else {
      projection.Init(point, surface);
      given = true;
    }
    return projection.NbPoints() != 0 && projection.LowerDistance() <= within;
  });
}

// The surface of a face in global coordinates.
occ::handle<Geom_Surface> global_surface(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  if (surface.IsNull() || location.IsIdentity()) {
    return surface;
  }
  return occ::down_cast<Geom_Surface>(surface->Transformed(location.Transformation()));
}

// The parameter of the point of `curve` (from `first` to `last`) nearest
// `point`: the nearest of evenly spaced samples, then Newton's steps along
// the curve, kept within the range.
double nearest_parameter(const occ::handle<Geom_Curve>& curve, double first, double last, const gp_Pnt& point) {
  constexpr int kSamples = 64;
  double best = first;
  double nearest = curve->Value(first).SquareDistance(point);
  for (int k = 1; k <= kSamples; ++k) {
    const double t = first + (last - first) * k / kSamples;
    const double d = curve->Value(t).SquareDistance(point);
    if (d < nearest) {
      nearest = d;
      best = t;
    }
  }
  for (int step = 0; step < 8; ++step) {
    gp_Pnt at;
    gp_Vec tangent;
    curve->D1(best, at, tangent);
    const double speed = tangent.SquareMagnitude();
    if (!(speed > 1e-300)) {
      break;
    }
    const double next = std::clamp(best - gp_Vec(point, at).Dot(tangent) / speed, first, last);
    const bool settled = std::abs(next - best) <= 1e-14 * (1.0 + std::abs(best));
    best = next;
    if (settled) {
      break;
    }
  }
  return best;
}

// How far a conversion moved a face's boundary (boundary_moved): at the
// point that moved farthest past what the conversion explains there, else
// at the one that moved farthest; `at` is that point on the face before.
struct BoundaryMove {
  double distance = 0.0;
  double allowed = 0.0;
  gp_Pnt at;
  TopoDS_Edge edge; // the edge of the face before that the point lies on
  bool past = false;
};

// The boundary of `face` against that of `after`, the face the modifier
// made of it (a walk's conversion, mitcad#5202): each edge's points on the
// face's surface at its pcurve (each of a seam's two in turn) against the
// nearer of the new edge's points on the new face's surface at the same
// point of its curve (where the edge has a new curve, one of `curves`, at
// the point of the new curve nearest the old one's). A point may move by
// twice what the conversion explains there: the walk's tolerance at the
// edge (`within(edge)`, how far the surfaces there moved at most), how far
// the face's pcurve lay off the edge's curve before, and how far the new
// curve lies off the old one. A pcurve the projection put elsewhere on the
// new surface, or a new curve ending away from its corner, moves it
// farther; such a face still checks valid, the tolerances of its edges and
// vertices grown to cover the distance, and its area and the solid's
// volume move by little where the face is narrow (the rounding of a fin's
// crest 0.31 mm off the file's, mitcad#5202). The points lie in every knot
// span the edge runs through (measured_edge_parameters, mitcad#6818).
template <class Within>
BoundaryMove boundary_moved(const TopoDS_Face& face, const TopoDS_Face& after, const BRepTools_Modifier& modifier,
                            const ShapeData<Canonical::Edge>& curves, Within&& within) {
  BoundaryMove out;
  const occ::handle<Geom_Surface> before_surface = BRep_Tool::Surface(face);
  const occ::handle<Geom_Surface> after_surface = BRep_Tool::Surface(after);
  if (before_surface.IsNull() || after_surface.IsNull()) {
    return out;
  }
  constexpr int kSamples = 20;
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    double curve_first = 0.0;
    double curve_last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, curve_first, curve_last);
    const TopoDS_Edge made = TopoDS::Edge(modifier.ModifiedShape(edge));
    double made_first = 0.0;
    double made_last = 0.0;
    const occ::handle<Geom_Curve> made_curve = BRep_Tool::Curve(made, made_first, made_last);
    if (pcurve.IsNull() || curve.IsNull() || made_curve.IsNull() || !(first < last)) {
      continue;
    }
    // The new edge's pcurves on the new face (both of a seam).
    std::vector<occ::handle<Geom2d_Curve>> made_pcurves;
    const bool closed = BRep_Tool::IsClosed(made, after);
    for (const TopAbs_Orientation orientation : {TopAbs_FORWARD, TopAbs_REVERSED}) {
      if (orientation == TopAbs_REVERSED && !closed) {
        break;
      }
      double f = 0.0;
      double l = 0.0;
      const occ::handle<Geom2d_Curve> on =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(made.Oriented(orientation)), after, f, l);
      if (!on.IsNull()) {
        made_pcurves.push_back(on);
      }
    }
    if (made_pcurves.empty()) {
      continue;
    }
    const bool new_curve = curves.IsBound(edge);
    const double may = within(edge);
    for (const double t : measured_edge_parameters(curve, pcurve, before_surface, first, last, kSamples)) {
      const gp_Pnt2d uv = pcurve->Value(t);
      const gp_Pnt point = before_surface->Value(uv.X(), uv.Y());
      const gp_Pnt on_curve = curve->Value(t);
      const double made_t = new_curve ? nearest_parameter(made_curve, made_first, made_last, on_curve) : t;
      const gp_Pnt on_made = made_curve->Value(made_t);
      double distance = -1.0;
      for (const occ::handle<Geom2d_Curve>& on : made_pcurves) {
        const gp_Pnt2d made_uv = on->Value(made_t);
        const double d = after_surface->Value(made_uv.X(), made_uv.Y()).Distance(point);
        distance = distance < 0.0 ? d : std::min(distance, d);
      }
      const double allowed = 2.0 * (may + point.Distance(on_curve) + on_made.Distance(on_curve)) + kExact;
      const bool past = distance > allowed;
      const bool worse = past ? !out.past || distance - allowed > out.distance - out.allowed
                              : !out.past && distance > out.distance;
      if (worse) {
        out.distance = distance;
        out.allowed = allowed;
        out.at = point;
        out.edge = edge;
        out.past = past;
      }
    }
  }
  return out;
}

// The line or circle of a B-spline edge (an ellipse only where no circle
// lies within the edge's tolerance), or none.
std::optional<Canonical::Edge> analytic_edge(const TopoDS_Edge& edge, double exact) {
  if (BRep_Tool::Degenerated(edge)) {
    return std::nullopt;
  }
  double first = 0.0;
  double last = 0.0;
  TopLoc_Location location;
  occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
  if (curve.IsNull() || !spline_curve(curve)) {
    return std::nullopt;
  }
  curve = occ::down_cast<Geom_Curve>(curve->Transformed(location.Transformation()));
  GeomConvert_CurveToAnaCurve convert(curve);
  occ::handle<Geom_Curve> analytic;
  Canonical::Edge out;
  const bool done = convert.ConvertToAnalytical(exact, analytic, first, last, out.first, out.last);
  double gap = convert.Gap();
  // OCCT takes the line, circle or ellipse that lies nearest the curve.
  // Along a short arc an ellipse touching the arc's circle can lie a little
  // nearer, well within the tolerance, though the edge is an arc of that
  // circle (mitcad#3885: a letter's notch flat 0.048 mm long on a radius of
  // 55 became an ellipse whose centre lay 1.06 mm off the axis, radii 56.06
  // and 55.53, and the rounding along that edge failed in OCCT's walk; with
  // its circle it builds). So an ellipse is taken only where no circle lies
  // within the edge's own tolerance: where one lies within `exact`, the
  // edge takes that circle; where one lies only within the edge's
  // tolerance, the edge keeps its B-spline.
  if (done && !analytic.IsNull() && analytic->IsKind(STANDARD_TYPE(Geom_Ellipse))) {
    const double own = std::max(exact, BRep_Tool::Tolerance(edge));
    GeomConvert_CurveToAnaCurve to_circle(curve);
    to_circle.SetConvType(GeomConvert_Target);
    to_circle.SetTarget(GeomAbs_Circle);
    occ::handle<Geom_Curve> circle;
    Canonical::Edge on_circle;
    if (to_circle.ConvertToAnalytical(own, circle, first, last, on_circle.first, on_circle.last) &&
        !circle.IsNull() && circle->IsKind(STANDARD_TYPE(Geom_Circle)) && to_circle.Gap() <= own) {
      if (to_circle.Gap() > exact) {
        return std::nullopt;
      }
      analytic = circle;
      out = on_circle;
      gap = to_circle.Gap();
    }
  }
  // (mitcad#5958) OCCT takes a circle or an ellipse where it lies nearer
  // than the line, also one that is all but straight: a side's edge swept
  // along a line, straight within a few micrometres, became a circle of
  // radius 7.9e6 mm, its ends then placed millions of mm from its vertices
  // (the circle's parameters lose their precision at that radius). A conic
  // wider than a thousand times the edge's chord where a line lies within
  // `exact` is taken as that line.
  if (done && !analytic.IsNull() && gap <= exact &&
      (analytic->IsKind(STANDARD_TYPE(Geom_Circle)) || analytic->IsKind(STANDARD_TYPE(Geom_Ellipse)))) {
    constexpr double kFlat = 1000.0;
    const occ::handle<Geom_Ellipse> ellipse = occ::down_cast<Geom_Ellipse>(analytic);
    const double radius = !ellipse.IsNull() ? ellipse->MajorRadius() : occ::down_cast<Geom_Circle>(analytic)->Radius();
    const double chord = curve->Value(first).Distance(curve->Value(last));
    if (radius > kFlat * chord) {
      GeomConvert_CurveToAnaCurve to_line(curve);
      to_line.SetConvType(GeomConvert_Target);
      to_line.SetTarget(GeomAbs_Line);
      occ::handle<Geom_Curve> line;
      Canonical::Edge on_line;
      if (to_line.ConvertToAnalytical(exact, line, first, last, on_line.first, on_line.last) && !line.IsNull() &&
          line->IsKind(STANDARD_TYPE(Geom_Line)) && to_line.Gap() <= exact) {
        analytic = line;
        out = on_line;
        gap = to_line.Gap();
      }
    }
  }
  if (!done || analytic.IsNull() || gap > exact || spline_curve(analytic) || !(out.first < out.last)) {
    return std::nullopt;
  }
  // The ends where the vertices are.
  TopoDS_Vertex start;
  TopoDS_Vertex end;
  TopExp::Vertices(edge, start, end);
  if (start.IsNull() || end.IsNull() || start.IsSame(end)) {
    return std::nullopt;
  }
  const double tolerance = std::max(BRep_Tool::Tolerance(start), BRep_Tool::Tolerance(end)) + exact;
  if (analytic->Value(out.first).Distance(BRep_Tool::Pnt(start)) > tolerance ||
      analytic->Value(out.last).Distance(BRep_Tool::Pnt(end)) > tolerance) {
    return std::nullopt;
  }
  out.curve = analytic;
  return out;
}

bool elementary(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  return !surface.IsNull() && surface->IsKind(STANDARD_TYPE(Geom_ElementarySurface));
}

// Whether `surface` (global coordinates) is regular where it lies nearest
// `point`, within `within` of it: its two derivatives there span a plane
// (not a sphere's pole or a cone's apex).
bool regular_at(const occ::handle<Geom_Surface>& surface, const gp_Pnt& point, double within) {
  GeomAPI_ProjectPointOnSurf projection(point, surface);
  if (projection.NbPoints() == 0 || projection.LowerDistance() > within) {
    return false;
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  gp_Pnt on;
  gp_Vec du;
  gp_Vec dv;
  surface->D1(u, v, on, du, dv);
  const double scale = std::max(du.SquareMagnitude(), dv.SquareMagnitude());
  return scale > 0.0 && du.Crossed(dv).Magnitude() > 1e-6 * scale;
}

// The problems BRepCheck finds in `shape` and its sub-shapes, each kind once
// ("EDGE BRepCheck_InvalidCurveOnSurface, VERTEX ..."), for the trace.
std::string check_problems(const TopoDS_Shape& shape) {
  const BRepCheck_Analyzer analyzer(shape);
  std::vector<std::string> seen;
  const auto add = [&seen](const char* kind, const NCollection_List<BRepCheck_Status>& statuses) {
    for (const BRepCheck_Status status : statuses) {
      if (status == BRepCheck_NoError) {
        continue;
      }
      std::ostringstream text;
      BRepCheck::Print(status, text);
      std::string name = std::string(kind) + " " + text.str();
      name.erase(std::remove(name.begin(), name.end(), '\n'), name.end());
      if (std::find(seen.begin(), seen.end(), name) == seen.end()) {
        seen.push_back(name);
      }
    }
  };
  const std::pair<TopAbs_ShapeEnum, const char*> kinds[] = {
      {TopAbs_VERTEX, "VERTEX"}, {TopAbs_EDGE, "EDGE"}, {TopAbs_WIRE, "WIRE"}, {TopAbs_FACE, "FACE"}};
  for (const auto& kind : kinds) {
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> map;
    TopExp::MapShapes(shape, kind.first, map);
    for (int i = 1; i <= map.Extent(); ++i) {
      const occ::handle<BRepCheck_Result>& result = analyzer.Result(map(i));
      if (result.IsNull()) {
        continue;
      }
      add(kind.second, result->Status());
      for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
        add(kind.second, result->StatusOnShape());
      }
    }
  }
  std::string out;
  for (const std::string& name : seen) {
    out += (out.empty() ? "" : ", ") + name;
  }
  return out.empty() ? "no problem named" : out;
}

// Whether two faces are one face to a measure: on the same surface, the same
// way out, each edge of the one on the same curves as that of the other. The
// modifier makes a face anew where an edge of it lies on a converted face too,
// though nothing the face is measured by changed.
bool measured_alike(const TopoDS_Face& a, const TopoDS_Face& b) {
  TopLoc_Location a_at;
  TopLoc_Location b_at;
  if (a.Orientation() != b.Orientation() || BRep_Tool::Surface(a, a_at) != BRep_Tool::Surface(b, b_at) ||
      !a_at.IsEqual(b_at)) {
    return false;
  }
  const TopoDS_Face a_forward = TopoDS::Face(a.Oriented(TopAbs_FORWARD));
  const TopoDS_Face b_forward = TopoDS::Face(b.Oriented(TopAbs_FORWARD));
  TopExp_Explorer a_edges(a_forward, TopAbs_EDGE);
  TopExp_Explorer b_edges(b_forward, TopAbs_EDGE);
  for (; a_edges.More() && b_edges.More(); a_edges.Next(), b_edges.Next()) {
    const TopoDS_Edge& one = TopoDS::Edge(a_edges.Current());
    const TopoDS_Edge& other = TopoDS::Edge(b_edges.Current());
    if (one.IsEqual(other)) {
      continue;
    }
    TopLoc_Location one_at;
    TopLoc_Location other_at;
    double one_first = 0.0;
    double one_last = 0.0;
    double other_first = 0.0;
    double other_last = 0.0;
    if (one.Orientation() != other.Orientation() ||
        BRep_Tool::Curve(one, one_at, one_first, one_last) !=
            BRep_Tool::Curve(other, other_at, other_first, other_last) ||
        !one_at.IsEqual(other_at) || one_first != other_first || one_last != other_last) {
      return false;
    }
    // (A plane's pcurves are not stored but worked out from the curve.)
    bool one_stored = false;
    bool other_stored = false;
    const occ::handle<Geom2d_Curve> one_on =
        BRep_Tool::CurveOnSurface(one, a_forward, one_first, one_last, &one_stored);
    const occ::handle<Geom2d_Curve> other_on =
        BRep_Tool::CurveOnSurface(other, b_forward, other_first, other_last, &other_stored);
    if (one_stored != other_stored || (one_stored && one_on != other_on) || one_first != other_first ||
        one_last != other_last) {
      return false;
    }
  }
  return !a_edges.More() && !b_edges.More();
}

// How much the volume of the closed body `after` differs from that of
// `before`, integrated over the faces in which they differ alone
// (mitcad#4916). A closed body's volume is the sum of its faces' flux
// integrals about one point, so the faces the two bodies share (the same
// face, placed and oriented alike) cancel and the faces of one alone,
// integrated about one point together, give the difference. A conversion
// changes a few faces of a body of hundreds or thousands (a text's letters
// rounded one by one), whose whole volume took far longer to integrate
// twice than those faces. Each face is integrated knot span by knot span and
// closed along its edges' own curves (analysis::closed_volume). The geometry
// kernel's integral takes one Gauss rule of at most 61 points over a whole
// edge: on a rim's rounding 35 mm long whose contacts were splines of three
// spans, each run through at another speed, it was 2.8 mm3 off a body of
// 51 029, and the right torus was refused for that (mitcad#7186).
double volume_change(const TopoDS_Shape& before, const TopoDS_Shape& after) {
  // The faces of `before` (by face and placement), with the orientations
  // they occur in.
  NCollection_IndexedDataMap<TopoDS_Shape, std::vector<TopAbs_Orientation>, TopTools_ShapeMapHasher> left;
  for (TopExp_Explorer faces(before, TopAbs_FACE); faces.More(); faces.Next()) {
    const int index = left.FindIndex(faces.Current());
    if (index == 0) {
      left.Add(faces.Current(), std::vector<TopAbs_Orientation>(1, faces.Current().Orientation()));
    } else {
      left.ChangeFromIndex(index).push_back(faces.Current().Orientation());
    }
  }
  // The faces of `after` alone as they are and those of `before` alone
  // turned inside out, in ONE compound: the integral takes each shape
  // about its own rough centre (the mean of its vertices), and an open set
  // of faces has a volume only about a given point, so the faces made and
  // the faces gone integrated as two shapes (about two centres) did not
  // give the change: they missed it by about a cubic millimetre on a
  // design's chamfers and fillets and turned a conversion's check the
  // other way (mitcad#4916). Together they close, and their volume about
  // their one centre is the change.
  std::vector<TopoDS_Face> made;
  for (TopExp_Explorer faces(after, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Shape& face = faces.Current();
    const int index = left.FindIndex(face);
    if (index != 0) {
      std::vector<TopAbs_Orientation>& orientations = left.ChangeFromIndex(index);
      const auto same = std::find(orientations.begin(), orientations.end(), face.Orientation());
      if (same != orientations.end()) {
        orientations.erase(same);
        continue;
      }
    }
    made.push_back(TopoDS::Face(face));
  }
  // (A face made anew with nothing changed cancels its old one: the
  // free-form faces beside a rounding, of hundreds of spans, are not
  // integrated. By their surface, each once.)
  std::map<const Geom_Surface*, std::vector<std::size_t>> made_on;
  for (std::size_t k = 0; k < made.size(); ++k) {
    TopLoc_Location location;
    made_on[BRep_Tool::Surface(made[k], location).get()].push_back(k);
  }
  std::vector<char> cancelled(made.size(), 0);
  BRep_Builder builder;
  TopoDS_Compound differing;
  builder.MakeCompound(differing);
  for (int i = 1; i <= left.Extent(); ++i) {
    for (const TopAbs_Orientation orientation : left.FindFromIndex(i)) {
      const TopoDS_Face gone = TopoDS::Face(left.FindKey(i).Oriented(orientation));
      TopLoc_Location location;
      const auto on = made_on.find(BRep_Tool::Surface(gone, location).get());
      bool alike = false;
      if (on != made_on.end()) {
        for (const std::size_t k : on->second) {
          if (cancelled[k] == 0 && measured_alike(gone, made[k])) {
            cancelled[k] = 1;
            alike = true;
            break;
          }
        }
      }
      if (!alike) {
        builder.Add(differing, gone.Oriented(TopAbs::Reverse(orientation)));
      }
    }
  }
  for (std::size_t k = 0; k < made.size(); ++k) {
    if (cancelled[k] == 0) {
      builder.Add(differing, made[k]);
    }
  }
  return analysis::closed_volume(differing);
}

// The new surface of a converted face in global coordinates.
occ::handle<Geom_Surface> converted_surface(const TopoDS_Face& face, const Canonical::Face& analytic) {
  TopLoc_Location at;
  BRep_Tool::Surface(face, at);
  occ::handle<Geom_Surface> surface = analytic.surface;
  if (!at.IsIdentity()) {
    surface = occ::down_cast<Geom_Surface>(surface->Transformed(at.Transformation()));
  }
  return surface;
}

// The parameter on `curve` of the point of it nearest `point`, and how far
// that lies; false where there is none. (A line or circle in closed form,
// as an unbounded line has no bounds to search between.)
bool nearest_on(const occ::handle<Geom_Curve>& curve, const gp_Pnt& point, double& at, double& distance) {
  const GeomAdaptor_Curve adaptor(curve);
  if (adaptor.GetType() == GeomAbs_Line) {
    at = ElCLib::Parameter(adaptor.Line(), point);
  } else if (adaptor.GetType() == GeomAbs_Circle) {
    at = ElCLib::Parameter(adaptor.Circle(), point);
  } else {
    GeomAPI_ProjectPointOnCurve projection(point, curve);
    if (projection.NbPoints() == 0) {
      return false;
    }
    at = projection.LowerDistanceParameter();
  }
  distance = curve->Value(at).Distance(point);
  return true;
}

// The seam `seam` of a ring (a face closed round the axis of its new
// surface on that one seam, ring_placed) on the surface's own seam line,
// the iso line u = 0 of `surface` (global coordinates: a circle round a
// torus's tube or a sphere's meridian, a line along a cylinder or cone),
// from where its first vertex lies on it to where its last does, running
// the edge's way. Its pcurves are then the lines u = 0 and u = the period
// exactly (mitcad#4927: projected, the points of the walked seam, up to the
// fit's tolerance off that line, came out on either side of the period,
// and the converted ring did not check valid, its seam's two curves not a
// period apart and its wire open). None where the edge's middle or a vertex
// lies farther than ten times `exact` (and the vertex's tolerance) from the
// line, the edge is closed, or the surface is a sphere.
std::optional<Canonical::Edge> ring_seam(const TopoDS_Edge& seam, const occ::handle<Geom_Surface>& surface,
                                         double exact) {
  const TopoDS_Edge forward = TopoDS::Edge(seam.Oriented(TopAbs_FORWARD));
  TopoDS_Vertex start;
  TopoDS_Vertex end;
  TopExp::Vertices(forward, start, end);
  if (start.IsNull() || end.IsNull() || start.IsSame(end)) {
    return std::nullopt;
  }
  double first = 0.0;
  double last = 0.0;
  TopLoc_Location location;
  occ::handle<Geom_Curve> old = BRep_Tool::Curve(forward, location, first, last);
  if (old.IsNull() || !(first < last)) {
    return std::nullopt;
  }
  if (!location.IsIdentity()) {
    old = occ::down_cast<Geom_Curve>(old->Transformed(location.Transformation()));
  }
  // (A sphere's seam line is a half circle whose parameter, the latitude,
  // does not go round: its seam keeps its projection.)
  if (surface->IsKind(STANDARD_TYPE(Geom_SphericalSurface))) {
    return std::nullopt;
  }
  const occ::handle<Geom_Curve> iso = surface->UIso(0.0);
  if (iso.IsNull()) {
    return std::nullopt;
  }
  // Which way the edge runs along the line: its tangent at its middle.
  gp_Pnt middle;
  gp_Vec along;
  old->D1(0.5 * (first + last), middle, along);
  double at = 0.0;
  double off = 0.0;
  if (!nearest_on(iso, middle, at, off) || off > 10.0 * exact) {
    return std::nullopt;
  }
  gp_Pnt on;
  gp_Vec tangent;
  iso->D1(at, on, tangent);
  const bool reversed = along.Dot(tangent) < 0.0;
  const occ::handle<Geom_Curve> line = reversed ? iso->Reversed() : iso;
  Canonical::Edge out;
  for (const auto& end_of : {std::make_pair(start, &out.first), std::make_pair(end, &out.last)}) {
    double distance = 0.0;
    if (!nearest_on(line, BRep_Tool::Pnt(end_of.first), *end_of.second, distance) ||
        distance > 10.0 * exact + BRep_Tool::Tolerance(end_of.first)) {
      return std::nullopt;
    }
  }
  if (line->IsPeriodic() && out.last <= out.first) {
    out.last += line->Period();
  }
  if (!(out.first < out.last)) {
    return std::nullopt;
  }
  // The line's middle lies on the edge.
  GeomAPI_ProjectPointOnCurve back(line->Value(0.5 * (out.first + out.last)), old, first, last);
  if (back.NbPoints() == 0 || back.LowerDistance() > 10.0 * exact + BRep_Tool::Tolerance(forward)) {
    return std::nullopt;
  }
  out.curve = line;
  out.seam_line = true;
  // (The reversed line's parameter t is the surface's v = c - t: 2 pi - t
  // on a circle, -t on a line.)
  out.v0 = reversed ? iso->ReversedParameter(0.0) : 0.0;
  out.dv = reversed ? -1.0 : 1.0;
  return out;
}

// (mitcad#5958) The seam `seam` of a tube's side (a face closed round its
// new surface's u or v on that one seam, exact_surfaces' Around) on the
// surface's iso line through it, u = `iso` (`around` U: a line along a
// cylinder or an extrusion) or v = `iso` (V: a circle round a torus' or a
// revolution's axis), from where its first vertex lies on it to where its
// last does, running the edge's way. Its pcurves are then that line exactly
// on either side of the period, as a ring's seam's (ring_seam): projected,
// the points of the swept seam, up to the sweep's tolerance off the line,
// could come out on either side of the surface's own seam. None where the
// edge's middle or a vertex lies farther than ten times `exact` (and the
// vertex's tolerance) from the line, the edge is closed, or the line's
// points are not the surface's along the iso line at the parameters the
// pcurve gives them.
std::optional<Canonical::Edge> tube_seam(const TopoDS_Edge& seam, const occ::handle<Geom_Surface>& surface,
                                         Around around, double iso, double exact) {
  const TopoDS_Edge forward = TopoDS::Edge(seam.Oriented(TopAbs_FORWARD));
  TopoDS_Vertex start;
  TopoDS_Vertex end;
  TopExp::Vertices(forward, start, end);
  if (around == Around::None || start.IsNull() || end.IsNull() || start.IsSame(end)) {
    return std::nullopt;
  }
  double first = 0.0;
  double last = 0.0;
  TopLoc_Location location;
  occ::handle<Geom_Curve> old = BRep_Tool::Curve(forward, location, first, last);
  if (old.IsNull() || !(first < last)) {
    return std::nullopt;
  }
  if (!location.IsIdentity()) {
    old = occ::down_cast<Geom_Curve>(old->Transformed(location.Transformation()));
  }
  const bool in_u = around == Around::U;
  const occ::handle<Geom_Curve> iso_line = in_u ? surface->UIso(iso) : surface->VIso(iso);
  if (iso_line.IsNull()) {
    return std::nullopt;
  }
  // Which way the edge runs along the line: its tangent at its middle.
  gp_Pnt middle;
  gp_Vec along;
  old->D1(0.5 * (first + last), middle, along);
  double at = 0.0;
  double off = 0.0;
  if (!nearest_on(iso_line, middle, at, off) || off > 10.0 * exact) {
    return std::nullopt;
  }
  gp_Pnt on;
  gp_Vec tangent;
  iso_line->D1(at, on, tangent);
  const bool reversed = along.Dot(tangent) < 0.0;
  const occ::handle<Geom_Curve> line = reversed ? iso_line->Reversed() : iso_line;
  Canonical::Edge out;
  for (const auto& end_of : {std::make_pair(start, &out.first), std::make_pair(end, &out.last)}) {
    double distance = 0.0;
    if (!nearest_on(line, BRep_Tool::Pnt(end_of.first), *end_of.second, distance) ||
        distance > 10.0 * exact + BRep_Tool::Tolerance(end_of.first)) {
      return std::nullopt;
    }
  }
  if (line->IsPeriodic() && out.last <= out.first) {
    out.last += line->Period();
  }
  if (!(out.first < out.last)) {
    return std::nullopt;
  }
  // The line's middle lies on the edge.
  GeomAPI_ProjectPointOnCurve back(line->Value(0.5 * (out.first + out.last)), old, first, last);
  if (back.NbPoints() == 0 || back.LowerDistance() > 10.0 * exact + BRep_Tool::Tolerance(forward)) {
    return std::nullopt;
  }
  out.curve = line;
  out.iso_seam = true;
  out.iso = iso;
  // (The reversed line's parameter t is the iso line's c - t: 2 pi - t on a
  // circle, -t on a line.)
  out.v0 = reversed ? iso_line->ReversedParameter(0.0) : 0.0;
  out.dv = reversed ? -1.0 : 1.0;
  // The surface's points at the pcurve's parameters are the line's.
  constexpr int kChecks = 8;
  for (int k = 0; k <= kChecks; ++k) {
    const double t = out.first + (out.last - out.first) * k / kChecks;
    const double running = out.v0 + out.dv * t;
    const gp_Pnt point = in_u ? surface->Value(iso, running) : surface->Value(running, iso);
    if (point.Distance(line->Value(t)) > kExact) {
      return std::nullopt;
    }
  }
  return out;
}

// A surface's meridian about an axis, in the axis's half plane: (distance
// from the axis, height along it). A line through `at` along `along` (a
// cylinder, a cone, a plane square to the axis) or a circle about `at` of
// `radius` (a torus's tube, a sphere centred on the axis).
struct Meridian {
  bool circle = false;
  gp_Pnt2d at;
  gp_Dir2d along;
  double radius = 0.0;
};

// The meridian of `surface` (global coordinates) about `axis`, or none
// where it is no cylinder, cone, torus about that axis, sphere centred on
// it or plane square to it.
std::optional<Meridian> meridian_of(const occ::handle<Geom_Surface>& surface, const gp_Ax1& axis) {
  const GeomAdaptor_Surface adaptor(surface);
  const gp_Dir& direction = axis.Direction();
  const gp_Lin line(axis);
  const auto height = [&](const gp_Pnt& point) { return gp_Vec(axis.Location(), point).Dot(gp_Vec(direction)); };
  const auto coaxial = [&](const gp_Ax1& other) {
    return other.Direction().IsParallel(direction, 1e-9) && line.Distance(other.Location()) <= Precision::Confusion();
  };
  Meridian out;
  switch (adaptor.GetType()) {
  case GeomAbs_Plane: {
    const gp_Pln plane = adaptor.Plane();
    if (!plane.Axis().Direction().IsParallel(direction, 1e-9)) {
      return std::nullopt;
    }
    out.at = gp_Pnt2d(0.0, height(plane.Location()));
    out.along = gp_Dir2d(1.0, 0.0);
    return out;
  }
  case GeomAbs_Cylinder: {
    const gp_Cylinder cylinder = adaptor.Cylinder();
    if (!coaxial(cylinder.Axis())) {
      return std::nullopt;
    }
    out.at = gp_Pnt2d(cylinder.Radius(), height(cylinder.Location()));
    out.along = gp_Dir2d(0.0, 1.0);
    return out;
  }
  case GeomAbs_Cone: {
    const gp_Cone cone = adaptor.Cone();
    if (!coaxial(cone.Axis())) {
      return std::nullopt;
    }
    // The radius grows by tan(semi-angle) along the cone's own axis.
    const double way = cone.Axis().Direction().Dot(direction) > 0.0 ? 1.0 : -1.0;
    out.at = gp_Pnt2d(cone.RefRadius(), height(cone.Location()));
    out.along = gp_Dir2d(way * std::tan(cone.SemiAngle()), 1.0);
    return out;
  }
  case GeomAbs_Sphere: {
    const gp_Sphere sphere = adaptor.Sphere();
    if (line.Distance(sphere.Location()) > Precision::Confusion()) {
      return std::nullopt;
    }
    out.circle = true;
    out.at = gp_Pnt2d(0.0, height(sphere.Location()));
    out.radius = sphere.Radius();
    return out;
  }
  case GeomAbs_Torus: {
    const gp_Torus torus = adaptor.Torus();
    if (!coaxial(torus.Axis())) {
      return std::nullopt;
    }
    out.circle = true;
    out.at = gp_Pnt2d(torus.MajorRadius(), height(torus.Location()));
    out.radius = torus.MinorRadius();
    return out;
  }
  default:
    return std::nullopt;
  }
}

// The points where two meridians cross: none where two lines run side by
// side, a line passes a circle or two circles pass each other (also where
// they only touch: a rounding's tangent edge is not where they cross).
std::vector<gp_Pnt2d> crossings(const Meridian& a, const Meridian& b) {
  std::vector<gp_Pnt2d> out;
  if (!a.circle && !b.circle) {
    const double cross = a.along.Crossed(b.along);
    if (std::abs(cross) < 1e-12) {
      return out;
    }
    const gp_Vec2d between(a.at, b.at);
    const double t = between.Crossed(gp_Vec2d(b.along)) / cross;
    out.push_back(a.at.Translated(gp_Vec2d(a.along) * t));
    return out;
  }
  if (a.circle != b.circle) {
    const Meridian& line = a.circle ? b : a;
    const Meridian& circle = a.circle ? a : b;
    const gp_Vec2d along(line.along);
    const gp_Pnt2d foot = line.at.Translated(along * gp_Vec2d(line.at, circle.at).Dot(along));
    const double off = foot.Distance(circle.at);
    if (!(off < circle.radius)) {
      return out;
    }
    const double half = std::sqrt(circle.radius * circle.radius - off * off);
    out.push_back(foot.Translated(along * half));
    out.push_back(foot.Translated(along * -half));
    return out;
  }
  const double apart = a.at.Distance(b.at);
  if (apart < 1e-12 || !(apart < a.radius + b.radius) || !(apart > std::abs(a.radius - b.radius))) {
    return out;
  }
  const double along = (a.radius * a.radius - b.radius * b.radius + apart * apart) / (2.0 * apart);
  const double half = std::sqrt(std::max(0.0, a.radius * a.radius - along * along));
  const gp_Vec2d toward = gp_Vec2d(a.at, b.at) / apart;
  const gp_Vec2d across(-toward.Y(), toward.X());
  const gp_Pnt2d base = a.at.Translated(toward * along);
  out.push_back(base.Translated(across * half));
  out.push_back(base.Translated(across * -half));
  return out;
}

// The point where two meridians touch without crossing, within `within` of
// each other there: a rounding's tube against the cylinder, cone, plane,
// sphere or other tube it is tangent to. Midway between the two; none where
// they pass farther apart, two lines, and two circles so nearly one that the
// point is not fixed (pieces of one torus).
std::optional<gp_Pnt2d> touching(const Meridian& a, const Meridian& b, double within) {
  const auto midway = [](const gp_Pnt2d& p, const gp_Pnt2d& q) {
    return gp_Pnt2d(0.5 * (p.X() + q.X()), 0.5 * (p.Y() + q.Y()));
  };
  if (!a.circle && !b.circle) {
    return std::nullopt;
  }
  if (a.circle != b.circle) {
    const Meridian& line = a.circle ? b : a;
    const Meridian& circle = a.circle ? a : b;
    const gp_Vec2d along(line.along);
    const gp_Pnt2d foot = line.at.Translated(along * gp_Vec2d(line.at, circle.at).Dot(along));
    const gp_Vec2d toward(circle.at, foot);
    const double off = toward.Magnitude();
    if (!(circle.radius > 10.0 * within) || std::abs(off - circle.radius) > within) {
      return std::nullopt;
    }
    return midway(foot, circle.at.Translated(toward * (circle.radius / off)));
  }
  const Meridian& wide = a.radius >= b.radius ? a : b;
  const Meridian& narrow = a.radius >= b.radius ? b : a;
  const gp_Vec2d between(wide.at, narrow.at);
  const double apart = between.Magnitude();
  // (The narrower one within the wider, or beside it.)
  const bool inside = apart < wide.radius;
  const double gap = inside ? apart + narrow.radius - wide.radius : apart - narrow.radius - wide.radius;
  if (std::abs(gap) > within || !(apart > std::max(10.0 * within, 0.01 * wide.radius))) {
    return std::nullopt;
  }
  return midway(wide.at.Translated(between * (wide.radius / apart)),
                narrow.at.Translated(between * ((inside ? narrow.radius : -narrow.radius) / apart)));
}

// The meridian's direction at `point` on it (unit length; zero at a
// circle's centre).
gp_Vec2d meridian_tangent(const Meridian& meridian, const gp_Pnt2d& point) {
  if (!meridian.circle) {
    return gp_Vec2d(meridian.along);
  }
  const gp_Vec2d radial(meridian.at, point);
  const double length = radial.Magnitude();
  return length > 0.0 ? gp_Vec2d(-radial.Y() / length, radial.X() / length) : gp_Vec2d(0.0, 0.0);
}

// The circle about a common axis that the edge between faces on `one` and
// `other` (global coordinates; a cylinder, cone, sphere or torus about the
// axis of one of them, or a plane square to it) lies on exactly where the
// two cross there (a bevel's edge on the face it was cut from, a bevel
// meeting a torus) or touch there (a rounding's contact, below):
// the crossing of their meridians nearest the edge, as a circle round the
// axis running the edge's way from its first vertex to its last, round the
// whole turn on a closed edge. Both surfaces hold it, so the faces close
// along it (mitcad#4927: a bevel round a rim 500 mm out fitted as a cone
// within 1e-5, its edges left as the kernel's curves up to that far off
// the cone, no longer closed the volume, which moved by 9e-5 of the whole).
// None where the edge does not lie within ten times `within` (and its
// tolerance) of such a circle.
// Where the two meet at less than 3 degrees or do not cross, the point where
// their meridians touch (touching), the edge within three times `within` of
// that circle all along. The circle through three points of a short contact
// is no such circle (mitcad#6647: a contact 3.4 mm long on a radius of 15.5,
// within 2e-6 of its circle, got one with its centre 4.6e-4 beside the axis;
// as a line round the torus it lay 5.9e-5 off at the contact's end, and the
// rounding's last piece was refused its torus).
std::optional<Canonical::Edge> coaxial_circle(const TopoDS_Edge& edge, const occ::handle<Geom_Surface>& one,
                                              const occ::handle<Geom_Surface>& other, double within) {
  if (BRep_Tool::Degenerated(edge)) {
    return std::nullopt;
  }
  const TopoDS_Edge forward = TopoDS::Edge(edge.Oriented(TopAbs_FORWARD));
  TopoDS_Vertex start;
  TopoDS_Vertex end;
  TopExp::Vertices(forward, start, end);
  double first = 0.0;
  double last = 0.0;
  TopLoc_Location location;
  occ::handle<Geom_Curve> old = BRep_Tool::Curve(forward, location, first, last);
  if (start.IsNull() || end.IsNull() || old.IsNull() || !(first < last)) {
    return std::nullopt;
  }
  if (!location.IsIdentity()) {
    old = occ::down_cast<Geom_Curve>(old->Transformed(location.Transformation()));
  }
  const double reach = 10.0 * within + BRep_Tool::Tolerance(forward);
  for (const occ::handle<Geom_Surface>& revolved : {one, other}) {
    const occ::handle<Geom_ElementarySurface> elementary_surface = occ::down_cast<Geom_ElementarySurface>(revolved);
    if (elementary_surface.IsNull() || revolved->IsKind(STANDARD_TYPE(Geom_Plane))) {
      continue;
    }
    const gp_Ax1 axis = elementary_surface->Axis();
    const std::optional<Meridian> a = meridian_of(one, axis);
    const std::optional<Meridian> b = meridian_of(other, axis);
    if (!a || !b) {
      continue;
    }
    const gp_Lin line(axis);
    const gp_Vec up(axis.Direction());
    const auto in_meridian = [&](const gp_Pnt& point) {
      return gp_Pnt2d(line.Distance(point), gp_Vec(axis.Location(), point).Dot(up));
    };
    // The edge round the axis: its points all at one place in the meridian.
    const gp_Pnt2d middle = in_meridian(old->Value(0.5 * (first + last)));
    constexpr int kSamples = 8;
    bool round = true;
    for (int k = 0; k <= kSamples && round; ++k) {
      round = in_meridian(old->Value(first + (last - first) * k / kSamples)).Distance(middle) <= reach;
    }
    if (!round) {
      return std::nullopt;
    }
    std::optional<gp_Pnt2d> crossing;
    for (const gp_Pnt2d& point : crossings(*a, *b)) {
      if (!crossing || point.Distance(middle) < crossing->Distance(middle)) {
        crossing = point;
      }
    }
    if (crossing && (crossing->Distance(middle) > reach ||
                     std::abs(meridian_tangent(*a, *crossing).Crossed(meridian_tangent(*b, *crossing))) <
                         std::sin(3.0 * kPi / 180.0))) {
      crossing.reset();
    }
    if (!crossing) {
      // They touch: the edge follows that circle all along.
      crossing = touching(*a, *b, within);
      for (int k = 0; k <= kSamples && crossing; ++k) {
        if (in_meridian(old->Value(first + (last - first) * k / kSamples)).Distance(*crossing) > 3.0 * within) {
          crossing.reset();
        }
      }
    }
    if (!crossing || crossing->X() <= reach) {
      return std::nullopt;
    }
    // The circle, turning the edge's way, its x towards the first vertex.
    const gp_Pnt centre = axis.Location().Translated(up * crossing->Y());
    gp_Pnt point;
    gp_Vec tangent;
    old->D1(0.5 * (first + last), point, tangent);
    gp_Vec normal = up;
    if (normal.Crossed(gp_Vec(centre, point)).Dot(tangent) < 0.0) {
      normal.Reverse();
    }
    gp_Vec x(centre, BRep_Tool::Pnt(start));
    x -= normal.Normalized() * x.Dot(normal.Normalized());
    if (x.Magnitude() < 1e-9) {
      return std::nullopt;
    }
    const gp_Circ circle(gp_Ax2(centre, gp_Dir(normal), gp_Dir(x)), crossing->X());
    Canonical::Edge out;
    out.first = 0.0;
    out.last = start.IsSame(end) ? 2.0 * kPi : ElCLib::Parameter(circle, BRep_Tool::Pnt(end));
    if (!(out.last > 1e-9)) {
      return std::nullopt;
    }
    out.curve = new Geom_Circle(circle);
    // Its ends at the vertices, its middle on the edge.
    if (out.curve->Value(out.first).Distance(BRep_Tool::Pnt(start)) > reach + BRep_Tool::Tolerance(start) ||
        out.curve->Value(out.last).Distance(BRep_Tool::Pnt(end)) > reach + BRep_Tool::Tolerance(end)) {
      return std::nullopt;
    }
    GeomAPI_ProjectPointOnCurve back(out.curve->Value(0.5 * out.last), old, first, last);
    if (back.NbPoints() == 0 || back.LowerDistance() > reach) {
      return std::nullopt;
    }
    return out;
  }
  return std::nullopt;
}

// `result` with the faces `changed` (indices) on their new surfaces in
// `modification`: the edges of those faces converted where they are lines
// or circles (every face at them analytic), the edges' tolerances covering
// how far they lie from their faces, and the faces' names and the shape's
// notes kept. Null when the modifier fails or a changed face does not check
// valid. (OCCT failures are the caller's to catch.) An edge is taken as a
// line or circle within `exact`, or within the tolerance of a changed face
// at it where that is wider (Canonical::Face::exact, canonical_walked); the
// vertices of such an edge then cover how far its new curve and pcurves end
// from them. With `refused`, a null result says there what failed (the
// face's names and its problems, for the trace). Within a walk's tolerance
// a ring's seam goes on its surface's seam line (ring_seam) and an edge
// where two surfaces about one axis cross on the circle they share
// (coaxial_circle). With `culprits`, a null result lists there the changed
// faces (indices) it was refused for: a changed face that does not check
// valid or whose area moved, the changed faces beside a face that no
// longer checks valid or whose area moved, the changed faces at an edge
// whose corner lies too far off its ends, a changed face whose boundary
// moved past what the fits explain and those at the edge where an unchanged
// face's did (mitcad#6647: a ring's rounding within 1e-5 of its torus, its
// boundary moved 4e-5 where 2e-5 is explained, kept every other walked face
// of the body from its surface, the pieces of another torus 90 mm away among
// them), the changed face whose own share of the volume moved most past what
// its fit explains (none where the modifier failed or the face count
// changed). Of several changed faces refused alike, each that shares no edge
// with one listed before it: left as it was, a face leaves its edges as they
// were, and the face beside it is judged again without it.
ShapePtr modified(const Shape& result, const occ::handle<Canonical>& modification, const std::vector<int>& changed,
                  double exact, std::string* refused = nullptr, std::vector<int>* culprits = nullptr) {
  // The edges of those faces, where every face at the edge has an
  // analytic surface (the pcurves are then exact projections).
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(result.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  const auto blame = [&](int index) {
    if (culprits != nullptr && index >= 0 && std::find(culprits->begin(), culprits->end(), index) == culprits->end()) {
      culprits->push_back(index);
    }
  };
  // Whether `face` shares an edge with a culprit found so far.
  const auto beside_culprit = [&](const TopoDS_Shape& face) {
    if (culprits == nullptr || culprits->empty()) {
      return false;
    }
    for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
      const int index = faces_of.FindIndex(edges.Current());
      if (index == 0) {
        continue;
      }
      for (const TopoDS_Shape& other : faces_of(index)) {
        const int at = result.face_index(TopoDS::Face(other));
        if (at >= 0 && std::find(culprits->begin(), culprits->end(), at) != culprits->end()) {
          return true;
        }
      }
    }
    return false;
  };
  const auto blame_apart = [&](int index) {
    if (index >= 0 && !beside_culprit(result.face(index))) {
      blame(index);
    }
  };
  // The changed faces at an edge; false where there is none.
  const auto blame_changed_at = [&](const TopoDS_Shape& edge) {
    bool any = false;
    const int index = edge.IsNull() ? 0 : faces_of.FindIndex(edge);
    if (index != 0) {
      for (const TopoDS_Shape& face : faces_of(index)) {
        if (modification->faces.IsBound(face)) {
          blame(result.face_index(TopoDS::Face(face)));
          any = true;
        }
      }
    }
    return any;
  };
  // A ring's seam on its new surface's seam line (within a walk's
  // tolerance; canonical_dressup leaves rings as they are).
  for (const int i : changed) {
    const TopoDS_Face& face = result.face(i);
    const Canonical::Face* analytic = modification->faces.Seek(face);
    TopoDS_Edge seam;
    if (analytic == nullptr || !analytic->ring || analytic->exact <= kExact || seams_of(face, seam) != 1 ||
        modification->edges.IsBound(seam)) {
      continue;
    }
    if (std::optional<Canonical::Edge> on_seam = ring_seam(seam, converted_surface(face, *analytic), analytic->exact)) {
      modification->edges.Bind(seam, *on_seam);
    }
  }
  // (mitcad#5958) A tube's seam on its new surface's iso line through it.
  for (const int i : changed) {
    const TopoDS_Face& face = result.face(i);
    const Canonical::Face* analytic = modification->faces.Seek(face);
    TopoDS_Edge seam;
    if (analytic == nullptr || analytic->around == Around::None || seams_of(face, seam) != 1 ||
        modification->edges.IsBound(seam)) {
      continue;
    }
    if (std::optional<Canonical::Edge> on_seam =
            tube_seam(seam, converted_surface(face, *analytic), analytic->around, analytic->window,
                      std::max(analytic->exact, kExact))) {
      modification->edges.Bind(seam, *on_seam);
    }
  }
  // The new or own surface of a face at an edge (global coordinates).
  const auto surface_at = [&](const TopoDS_Shape& face) {
    if (const Canonical::Face* analytic = modification->faces.Seek(face)) {
      return converted_surface(TopoDS::Face(face), *analytic);
    }
    return global_surface(TopoDS::Face(face));
  };
  // How far the edge may lie from its line or circle: `exact`, or the
  // widest tolerance of a changed face at it.
  const auto within_at = [&](const NCollection_List<TopoDS_Shape>& faces) {
    double within = exact;
    for (const TopoDS_Shape& face : faces) {
      if (const Canonical::Face* changed_face = modification->faces.Seek(face)) {
        within = std::max(within, changed_face->exact);
      }
    }
    return within;
  };
  for (const int i : changed) {
    for (TopExp_Explorer edges(result.face(i), TopAbs_EDGE); edges.More(); edges.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
      if (modification->edges.IsBound(edge)) {
        continue;
      }
      const int index = faces_of.FindIndex(edge);
      if (index == 0) {
        continue;
      }
      bool all_analytic = true;
      for (const TopoDS_Shape& face : faces_of(index)) {
        all_analytic = all_analytic && !BRep_Tool::IsClosed(edge, TopoDS::Face(face)) &&
                       (modification->faces.IsBound(face) || elementary(TopoDS::Face(face)));
      }
      if (!all_analytic) {
        continue;
      }
      const double within = within_at(faces_of(index));
      if (within > kExact && faces_of(index).Extent() == 2) {
        if (std::optional<Canonical::Edge> circle =
                coaxial_circle(edge, surface_at(faces_of(index).First()), surface_at(faces_of(index).Last()), within)) {
          modification->edges.Bind(edge, *circle);
          continue;
        }
      }
      if (std::optional<Canonical::Edge> analytic = analytic_edge(edge, within)) {
        modification->edges.Bind(edge, *analytic);
      }
    }
  }
  BRepTools_Modifier modifier(result.occt(), modification);
  if (!modifier.IsDone()) {
    if (refused != nullptr) {
      *refused = "the modifier failed";
    }
    return nullptr;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> old_vertices;
  TopExp::MapShapes(result.occt(), TopAbs_VERTEX, old_vertices);
  ShapeData<double> kernel_tolerance;
  std::string far_corner;
  // A new edge's tolerance covers how far it lies from its faces' surfaces:
  // an unchanged face's surface can lie off the exact curve by more than
  // the old edge's tolerance (mitcad#339: a stored cone 2.3e-7 off a ring's
  // exact circle, the edge's tolerance 1.7e-7; the cone no longer checked
  // valid).
  {
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> new_faces_of;
    TopExp::MapShapesAndUniqueAncestors(modifier.ModifiedShape(result.occt()), TopAbs_EDGE, TopAbs_FACE,
                                        new_faces_of);
    BRep_Builder builder;
    for (int i = 1; i <= faces_of.Extent(); ++i) {
      // With a wider tolerance (a sweep's sides) also the edges kept on
      // the changed faces: their new pcurves lie as far off their curves
      // as the sweep's surfaces lay off the analytic ones.
      const bool kept_on_changed =
          within_at(faces_of(i)) > kExact &&
          std::any_of(faces_of(i).begin(), faces_of(i).end(),
                      [&](const TopoDS_Shape& face) { return modification->faces.IsBound(face); });
      if (!modification->edges.IsBound(faces_of.FindKey(i)) && !kept_on_changed) {
        continue;
      }
      const TopoDS_Edge edge = TopoDS::Edge(modifier.ModifiedShape(faces_of.FindKey(i)));
      const int index = new_faces_of.FindIndex(edge);
      if (index == 0) {
        continue;
      }
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
      if (curve.IsNull()) {
        continue;
      }
      double deviation = 0.0;
      for (const TopoDS_Shape& face : new_faces_of(index)) {
        double f = 0.0;
        double l = 0.0;
        const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, TopoDS::Face(face), f, l);
        const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(face));
        if (pcurve.IsNull() || surface.IsNull()) {
          continue;
        }
        for (int k = 0; k <= 20; ++k) {
          const double t = first + (last - first) * k / 20.0;
          const gp_Pnt2d uv = pcurve->Value(t);
          deviation = std::max(deviation, surface->Value(uv.X(), uv.Y()).Distance(curve->Value(t)));
        }
      }
      // (The edge is the modifier's new one; its vertices may be the
      // input's, and are left as they are.)
      if (1.1 * deviation > BRep_Tool::Tolerance(edge)) {
        builder.UpdateEdge(edge, 1.1 * deviation);
      }
      // Within a walk's tolerance (canonical_walked) the new curve and
      // pcurves end as far from the vertex the kernel put there, up to
      // 1e-4, and BRepCheck finds the vertex off them where its tolerance is
      // the kernel's (the eight bevels of a chamfered outline's arcs, a
      // rounding's ball corners: the converted body did not check valid,
      // mitcad#4927). A vertex the modifier made anew covers that distance;
      // the result's own vertices (also the input's) are left as they are.
      if (within_at(faces_of(i)) > kExact) {
        for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
          if (vertex.IsNull() || old_vertices.Contains(vertex)) {
            continue;
          }
          // (The tolerance the vertex had, the kernel's, before an edge
          // before this one widened it.)
          const double* known = kernel_tolerance.Seek(vertex);
          const double kernel = known != nullptr ? *known : BRep_Tool::Tolerance(vertex);
          if (known == nullptr) {
            kernel_tolerance.Bind(vertex, kernel);
          }
          const double t = BRep_Tool::Parameter(vertex, edge);
          const gp_Pnt at = BRep_Tool::Pnt(vertex);
          double off = curve->Value(t).Distance(at);
          for (const TopoDS_Shape& face : new_faces_of(index)) {
            double f = 0.0;
            double l = 0.0;
            const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, TopoDS::Face(face), f, l);
            const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(face));
            if (pcurve.IsNull() || surface.IsNull()) {
              continue;
            }
            const gp_Pnt2d uv = pcurve->Value(t);
            off = std::max(off, surface->Value(uv.X(), uv.Y()).Distance(at));
          }
          // At most as far as the kernel's tolerances and the fits explain:
          // the old curve ended within the vertex's tolerance and its
          // pcurves within the edge's, and the new ones lie within the
          // walk's tolerance of those. Farther, a new curve or pcurve ends
          // away from the corner, and a vertex widened to cover it hides
          // the move from the validity check (mitcad#5202).
          const double may = kernel + BRep_Tool::Tolerance(TopoDS::Edge(faces_of.FindKey(i))) +
                             3.0 * within_at(faces_of(i)) + kExact;
          if (off > may) {
            if (far_corner.empty()) {
              const int at_face = result.face_index(TopoDS::Face(faces_of(i).First()));
              char text[160];
              std::snprintf(text, sizeof(text),
                            " converted: a corner lies %.3g off its new edges' ends (%.3g allowed)", off, may);
              far_corner = (at_face >= 0 ? trace_names(result.face_names(at_face)) : std::string("[]")) + text;
            }
            blame_changed_at(faces_of.FindKey(i));
          }
          if (1.1 * off > BRep_Tool::Tolerance(vertex)) {
            builder.UpdateVertex(vertex, 1.1 * off);
          }
        }
      }
    }
  }
  if (!far_corner.empty()) {
    if (refused != nullptr) {
      *refused = far_corner;
    }
    return nullptr;
  }
  // A degenerated edge of a changed face (a walked surface's side shrunk
  // to a point: a rounding's corner where its contact with a face is one
  // point) where the new surface is regular (a sphere whose poles lie off
  // the face, poles_off) has no pcurve on it and nothing to bound: the
  // edges on either side meet there in (u, v) as well. It is taken out of
  // the face's wire, as a degenerated edge belongs only where a surface
  // folds; at a pole it stays as it was (mitcad#5099). Spheres only: the
  // other surfaces' conversions with such an edge stay refused, as before.
  const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
  bool reshaped = false;
  for (const int i : changed) {
    const TopoDS_Face face = TopoDS::Face(modifier.ModifiedShape(result.face(i)));
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    if (surface.IsNull() || !surface->IsKind(STANDARD_TYPE(Geom_SphericalSurface))) {
      continue;
    }
    const double within = modification->faces.Find(result.face(i)).exact;
    for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More() && !surface.IsNull(); edges.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
      double first = 0.0;
      double last = 0.0;
      if (!BRep_Tool::Degenerated(edge) || !BRep_Tool::CurveOnSurface(edge, face, first, last).IsNull()) {
        continue;
      }
      const TopoDS_Vertex vertex = TopExp::FirstVertex(edge);
      const bool regular =
          !vertex.IsNull() &&
          regular_at(surface, BRep_Tool::Pnt(vertex), 10.0 * std::max(BRep_Tool::Tolerance(vertex), within));
      if (regular) {
        reshape->Remove(edge);
        reshaped = true;
      }
      if (walked_trace_on() && !vertex.IsNull()) {
        const gp_Pnt at = BRep_Tool::Pnt(vertex);
        std::fprintf(stderr,
                     "dressup-trace: a degenerated edge of a converted face at (%.4f, %.4f, %.4f), no pcurve on "
                     "the new surface: %s\n",
                     at.X(), at.Y(), at.Z(),
                     regular ? "taken out (the surface is regular there)" : "kept (the surface folds there)");
      }
    }
  }
  TopoDS_Shape whole = modifier.ModifiedShape(result.occt());
  if (reshaped) {
    whole = reshape->Apply(whole);
  }
  const auto image = [&](const TopoDS_Shape& shape) -> TopoDS_Shape {
    const TopoDS_Shape modified_shape = modifier.ModifiedShape(shape);
    return reshaped ? reshape->Value(modified_shape) : modified_shape;
  };
  // A walk's conversion (canonical_walked) keeps every face it touches as
  // large as it was, within a hundredth: a face whose surface moves by up
  // to 1e-4 changes its area by far less, a face with an edge's pcurve put
  // a turn away (the seam through the face) by about the whole turn's strip
  // or more; BRepCheck finds such a face valid (mitcad#4927: a rim's
  // rounding but for a notch, a rounding round a loop, the volume of the
  // body several hundred mm3 off).
  const bool walked = std::any_of(changed.begin(), changed.end(), [&](int i) {
    const Canonical::Face* face = modification->faces.Seek(result.face(i));
    return face != nullptr && face->exact > kExact;
  });
  // (Span by span, as the volume below, mitcad#7186.)
  const auto area_of = [](const TopoDS_Shape& face) { return analysis::surface_properties(face).Mass(); };
  const auto area_kept = [&](const TopoDS_Shape& face, std::string& problem) {
    if (!walked) {
      return true;
    }
    const double before = area_of(face);
    const double after = area_of(image(face));
    if (std::abs(after - before) <= 0.01 * std::abs(before) + 1e-9) {
      return true;
    }
    char text[128];
    std::snprintf(text, sizeof(text), "its area went from %.6g to %.6g", before, after);
    problem = text;
    return false;
  };
  std::string problem;
  bool all_kept = true;
  for (const int i : changed) {
    const bool valid = BRepCheck_Analyzer(image(result.face(i))).IsValid();
    if (valid && area_kept(result.face(i), problem)) {
      continue;
    }
    if (all_kept && refused != nullptr) {
      *refused = trace_names(result.face_names(i)) +
                 " converted: " + (valid ? problem : check_problems(image(result.face(i))));
    }
    all_kept = false;
    if (culprits == nullptr) {
      return nullptr;
    }
    blame_apart(i);
  }
  if (!all_kept) {
    return nullptr;
  }
  // The other faces of the new edges too (their pcurves are new), each once.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> beside;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    if (!modification->edges.IsBound(faces_of.FindKey(i))) {
      continue;
    }
    for (const TopoDS_Shape& face : faces_of(i)) {
      if (modification->faces.IsBound(face) || beside.Contains(face)) {
        continue;
      }
      beside.Add(face);
      const bool valid = BRepCheck_Analyzer(image(face)).IsValid();
      if (!valid || !area_kept(face, problem)) {
        if (refused != nullptr) {
          const int at = result.face_index(TopoDS::Face(face));
          *refused = (at >= 0 ? trace_names(result.face_names(at)) : std::string("[]")) +
                     " beside a converted one: " + (valid ? problem : check_problems(image(face)));
        }
        // (The converted faces across its edges.)
        for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
          const int index = faces_of.FindIndex(edges.Current());
          if (index == 0) {
            continue;
          }
          for (const TopoDS_Shape& other : faces_of(index)) {
            if (modification->faces.IsBound(other)) {
              blame(result.face_index(TopoDS::Face(other)));
            }
          }
        }
        return nullptr;
      }
    }
  }
  std::vector<Shape::NamedFace> named;
  named.reserve(static_cast<std::size_t>(result.face_count()));
  for (int i = 0; i < result.face_count(); ++i) {
    named.push_back({image(result.face(i)), result.face_names(i)});
  }
  auto out = std::make_shared<Shape>(whole, named);
  if (out->face_count() != result.face_count()) {
    if (refused != nullptr) {
      *refused = "the converted body has another number of faces";
    }
    return nullptr;
  }
  // A walk's conversion keeps the boundary of every face it touches where
  // it was, within what the fits explain (boundary_moved): the area and
  // volume checks above and below do not see a boundary moved along a
  // narrow face (mitcad#5202: the rounding of a fin's crest, its body 0.31
  // mm off the file's there, its area and the solid's volume all but
  // kept). With the trace, a line for each converted face says how far
  // its boundary moved at most.
  if (walked) {
    const auto within_edge = [&](const TopoDS_Edge& edge) {
      const int index = faces_of.FindIndex(edge);
      return index == 0 ? exact : within_at(faces_of(index));
    };
    const bool trace = walked_trace_on();
    std::vector<TopoDS_Shape> touched;
    for (const int i : changed) {
      touched.push_back(result.face(i));
    }
    for (int i = 1; i <= beside.Extent(); ++i) {
      touched.push_back(beside.FindKey(i));
    }
    bool all_there = true;
    for (const TopoDS_Shape& shape : touched) {
      const TopoDS_Face& face = TopoDS::Face(shape);
      const BoundaryMove moved = boundary_moved(face, TopoDS::Face(image(face)), modifier,
                                                modification->edges, within_edge);
      const int at = result.face_index(face);
      const std::string names = at >= 0 ? trace_names(result.face_names(at)) : std::string("[]");
      const bool converted = modification->faces.IsBound(face);
      if (trace && converted) {
        std::fprintf(stderr,
                     "dressup-trace: walked face %s: its boundary moved %.3g at most, %.3g allowed there, at (%.4f, "
                     "%.4f, %.4f)\n",
                     names.c_str(), moved.distance, moved.allowed, moved.at.X(), moved.at.Y(), moved.at.Z());
      }
      if (moved.past) {
        if (all_there && refused != nullptr) {
          char text[256];
          std::snprintf(text, sizeof(text),
                        "%s its boundary moved %.3g at (%.4f, %.4f, %.4f), more than the %.3g its fit explains there",
                        converted ? " converted:" : " beside a converted one:", moved.distance, moved.at.X(),
                        moved.at.Y(), moved.at.Z(), moved.allowed);
          *refused = names + text;
        }
        all_there = false;
        if (culprits == nullptr) {
          return nullptr;
        }
        if (converted) {
          blame_apart(at);
        } else if (!beside_culprit(face) && !blame_changed_at(moved.edge)) {
          // (An edge of no changed face: those at the face's other edges.)
          for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
            blame_changed_at(edges.Current());
          }
        }
      }
    }
    if (!all_there) {
      return nullptr;
    }
  }
  // A walk's conversion keeps the solid's volume too: a surface within e of
  // a face of area A moves the volume by at most e * A, but where the edges
  // stay up to e off the new surface along a long rim far from the origin
  // the faces no longer close the volume and it moves by about the gap's
  // strip times the distance from the origin (mitcad#4927: the bevel of a
  // rim 500 mm out, a cone within 1e-5, the volume 0.11 mm3 or 9e-5 of the
  // whole up). Allowed: twice what the fits explain, and 1e-5 of the whole.
  if (walked && TopExp_Explorer(result.occt(), TopAbs_SOLID).More()) {
    double moved = 0.0;
    for (const int i : changed) {
      const Canonical::Face* face = modification->faces.Seek(result.face(i));
      const double within = face != nullptr ? std::max(face->exact, exact) : exact;
      moved += within * std::abs(area_of(result.face(i)));
    }
    // (The volume after as the volume before and the change over the faces
    // the conversion made anew: mitcad#4916.) The whole body's volume, for
    // the share of it allowed, only where the change passes what the fits
    // explain: a change within that passes whatever the body's volume, and
    // integrating the whole body (hundreds of walked faces along a gear's
    // flanks, rounded on both sides) at every round of the conversion made
    // a design's open run on (mitcad#5380).
    throw_if_cancelled();
    const double change = volume_change(result.occt(), out->occt());
    double before = 0.0;
    if (std::abs(change) > 2.0 * moved + 1e-9) {
      before = analysis::volume_properties(result.occt()).Mass();
    }
    if (std::abs(change) > 2.0 * moved + 1e-5 * std::abs(before) + 1e-9) {
      // The converted face whose own share of the volume (the shell's
      // integral over it) moved most past what its fit explains.
      int worst = -1;
      double most = 0.0;
      for (const int i : changed) {
        const Canonical::Face* face = modification->faces.Seek(result.face(i));
        const double within = face != nullptr ? std::max(face->exact, exact) : exact;
        const double own_change =
            analysis::closed_volume(image(result.face(i))) - analysis::closed_volume(result.face(i));
        const double past = std::abs(own_change) - 2.0 * within * std::abs(area_of(result.face(i)));
        if (past > most) {
          most = past;
          worst = i;
        }
      }
      if (refused != nullptr) {
        char text[512];
        std::snprintf(text, sizeof(text),
                      "the volume went from %.6f to %.6f, more than the fitted surfaces explain; most at %s", before,
                      before + change,
                      worst >= 0 ? trace_names(result.face_names(worst)).c_str() : "no one face");
        *refused = text;
      }
      blame(worst);
      return nullptr;
    }
  }
  out->set_unified(result.unified());
  out->copy_notes(result);
  return out;
}

// `modified`, a face at a time: where the converted body is refused for
// some of the changed faces (`modified`'s culprits), those faces keep the
// surfaces the kernel gave them and the others are converted again, at
// most kRounds times; `changed` is left holding the faces converted. Before
// a face is left so, `replace` may give it another placing of its surface
// (canonical_dressup: its seam opposite its middle) for one more try. With
// `trace` a "dressup-trace:" line names each face left and why. Null where
// nothing is left to convert, a refusal names no face, or `keep_going`
// says the faces left are not worth converting (canonical_walked: none
// beyond 1e-7 left).
template <class Replace, class KeepGoing>
ShapePtr modified_by_face(const Shape& result, const occ::handle<Canonical>& modification, std::vector<int>& changed,
                          double exact, bool trace, const char* what, Replace&& replace, KeepGoing&& keep_going) {
  constexpr int kRounds = 6;
  for (int round = 0; !changed.empty(); ++round) {
    // (Each round a whole conversion of the body: stopped between rounds
    // on a cancel or the dressup's time limit, mitcad#5380.)
    throw_if_cancelled();
    std::string refused;
    std::vector<int> culprits;
    // (The edges are bound anew for the faces now changed.)
    modification->edges.Clear();
    ShapePtr out = modified(result, modification, changed, exact, trace ? &refused : nullptr, &culprits);
    if (out) {
      return out;
    }
    if (trace) {
      std::fprintf(stderr, "dressup-trace: %s: the converted body did not check valid (%s)\n", what,
                   refused.c_str());
    }
    if (culprits.empty() || round + 1 >= kRounds) {
      return nullptr;
    }
    for (const int i : culprits) {
      const TopoDS_Face& face = result.face(i);
      if (replace(face)) {
        if (trace) {
          std::fprintf(stderr, "dressup-trace: %s: face %s tried again with its seam opposite its middle\n", what,
                       trace_names(result.face_names(i)).c_str());
        }
        continue;
      }
      modification->faces.UnBind(face);
      changed.erase(std::remove(changed.begin(), changed.end(), i), changed.end());
      if (trace) {
        std::fprintf(stderr, "dressup-trace: %s: face %s left as the kernel built it, the others converted again\n",
                     what, trace_names(result.face_names(i)).c_str());
      }
    }
    if (!keep_going()) {
      return nullptr;
    }
  }
  return nullptr;
}

} // namespace

occ::handle<Geom_Surface> revolution_on_axis(const TopoDS_Face& face, const gp_Ax1& axis, double within,
                                             double* deviation) {
  // The face's points (a grid over its parameter bounds) in the axis's
  // meridian: (distance from the axis, height along it).
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface own(face, false);
  const gp_Pnt origin = axis.Location();
  const gp_Vec along(axis.Direction());
  constexpr int kGrid = 12;
  std::vector<double> rho;
  std::vector<double> height;
  rho.reserve((kGrid + 1) * (kGrid + 1));
  height.reserve((kGrid + 1) * (kGrid + 1));
  for (int i = 0; i <= kGrid; ++i) {
    for (int j = 0; j <= kGrid; ++j) {
      const gp_Vec to(origin, own.Value(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid));
      const double h = to.Dot(along);
      rho.push_back((to - along * h).Magnitude());
      height.push_back(h);
    }
  }
  // A line in the meridian: a cylinder, a cone or a plane square to the axis.
  double lx = 0.0;
  double ly = 0.0;
  double ldx = 0.0;
  double ldy = 0.0;
  double line_off = 0.0;
  fit_line(rho, height, lx, ly, ldx, ldy, line_off);
  // A circle in the meridian: a torus, or a sphere with its centre on the axis.
  double ca = 0.0;
  double cb = 0.0;
  double cr = 0.0;
  double circle_off = 0.0;
  const bool circle = fit_circle(rho, height, ca, cb, cr, circle_off);
  // How far the face lies off them in every knot span, not at the fitted
  // points alone (mitcad#6818); the fits stay those of the even grid.
  if (line_off <= within || (circle && circle_off <= within)) {
    each_measured_point(face, kGrid, [&](const gp_Pnt& point) {
      const gp_Vec to(origin, point);
      const double h = to.Dot(along);
      const double r = (to - along * h).Magnitude();
      line_off = std::max(line_off, std::abs((h - ly) * ldx - (r - lx) * ldy));
      if (circle) {
        circle_off = std::max(circle_off, std::abs(std::hypot(r - ca, h - cb) - cr));
      }
      return line_off <= within || (circle && circle_off <= within);
    });
  }
  occ::handle<Geom_Surface> out;
  double off = 0.0;
  constexpr double kFlat = 1e-12;
  if (line_off <= within && (!circle || line_off <= circle_off)) {
    off = line_off;
    // (rho, h) = (lx, ly) + t (ldx, ldy).
    if (std::abs(ldx) <= kFlat) {
      if (lx > within) {
        out = new Geom_CylindricalSurface(gp_Ax3(origin.Translated(along * ly), axis.Direction()), lx);
      }
    } else if (std::abs(ldy) <= kFlat) {
      out = new Geom_Plane(gp_Ax3(origin.Translated(along * ly), axis.Direction()));
    } else {
      // The radius grows along the frame's axis by tan(angle): the axis's
      // direction turned where it shrinks along it.
      gp_Dir direction = axis.Direction();
      double slope = ldx / ldy;
      if (slope < 0.0) {
        direction.Reverse();
        slope = -slope;
      }
      const double angle = std::atan(slope);
      if (angle > 1e-9 && angle < kPi / 2.0 - 1e-9 && lx > 0.0) {
        out = new Geom_ConicalSurface(gp_Ax3(origin.Translated(along * ly), direction), angle, lx);
      }
    }
  } else if (circle && circle_off <= within && cr > within) {
    off = circle_off;
    const gp_Ax3 frame(origin.Translated(along * cb), axis.Direction());
    if (std::abs(ca) <= within) {
      out = new Geom_SphericalSurface(frame, cr);
    } else if (ca > cr + Precision::Confusion()) {
      out = new Geom_ToroidalSurface(frame, ca, cr);
    }
  }
  if (out.IsNull() || !lies_on(face, out, within)) {
    return occ::handle<Geom_Surface>();
  }
  if (deviation != nullptr) {
    *deviation = off;
  }
  return out;
}

occ::handle<Geom_Surface> cylinder_along(const TopoDS_Face& face, const gp_Dir& direction, double within,
                                         double* deviation) {
  // The face's points (a grid over its parameter bounds) seen along the
  // direction: their coordinates in a plane square to it.
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface own(face, false);
  const gp_Ax3 frame(gp::Origin(), direction);
  const gp_Vec x(frame.XDirection());
  const gp_Vec y(frame.YDirection());
  constexpr int kGrid = 12;
  std::vector<double> xs;
  std::vector<double> ys;
  xs.reserve((kGrid + 1) * (kGrid + 1));
  ys.reserve((kGrid + 1) * (kGrid + 1));
  for (int i = 0; i <= kGrid; ++i) {
    for (int j = 0; j <= kGrid; ++j) {
      const gp_Vec to(own.Value(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid).XYZ());
      xs.push_back(to.Dot(x));
      ys.push_back(to.Dot(y));
    }
  }
  // Points on a line seen so lie on a plane along the direction, not on a
  // cylinder (a circle through them would be as large as the fit allows).
  double lx = 0.0;
  double ly = 0.0;
  double ldx = 0.0;
  double ldy = 0.0;
  double line_off = 0.0;
  fit_line(xs, ys, lx, ly, ldx, ldy, line_off);
  double a = 0.0;
  double b = 0.0;
  double r = 0.0;
  double off = 0.0;
  if (!(line_off > within) || !fit_circle(xs, ys, a, b, r, off) || off > within || !(r > within)) {
    return occ::handle<Geom_Surface>();
  }
  // (In every knot span, as in revolution_on_axis.)
  if (!each_measured_point(face, kGrid, [&](const gp_Pnt& point) {
        const gp_Vec to(point.XYZ());
        off = std::max(off, std::abs(std::hypot(to.Dot(x) - a, to.Dot(y) - b) - r));
        return off <= within;
      })) {
    return occ::handle<Geom_Surface>();
  }
  const gp_Pnt centre = gp::Origin().Translated(x * a + y * b);
  const occ::handle<Geom_Surface> out = new Geom_CylindricalSurface(gp_Ax3(centre, direction), r);
  if (!lies_on(face, out, within)) {
    return occ::handle<Geom_Surface>();
  }
  if (deviation != nullptr) {
    *deviation = off;
  }
  return out;
}

ShapePtr canonical_dressup(const Shape& input, const Shape& result, double exact, bool seams_away, bool by_face) {
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<Canonical> modification = new Canonical();
    std::vector<int> changed;
    for (int i = 0; i < result.face_count(); ++i) {
      const TopoDS_Face& face = result.face(i);
      if (input.face_index(face) >= 0) {
        continue;
      }
      if (std::optional<Canonical::Face> analytic = analytic_face(face, exact, seams_away)) {
        modification->faces.Bind(face, *analytic);
        changed.push_back(i);
      }
    }
    if (changed.empty()) {
      return nullptr;
    }
    if (!by_face) {
      return modified(result, modification, changed, exact);
    }
    // A face refused with the recognized surface's own seam is tried once
    // more with the seam opposite its middle (a piece of a torus the seam
    // ran through), then left as the kernel built it.
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> turned;
    return modified_by_face(
        result, modification, changed, exact, walked_trace_on(), "faces exact within 1e-7",
        [&](const TopoDS_Face& face) {
          if (seams_away || turned.Contains(face)) {
            return false;
          }
          turned.Add(face);
          const std::optional<Canonical::Face> away = analytic_face(face, exact, true);
          if (!away) {
            return false;
          }
          modification->faces.ChangeFind(face) = *away;
          return true;
        },
        [] { return true; });
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

ShapePtr canonical_walked(const Shape& input, const Shape& result) {
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<Canonical> modification = new Canonical();
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
    TopExp::MapShapesAndUniqueAncestors(result.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
    // The surfaces of the input's faces: a face of the result on one of them
    // is an input face the dressup trimmed (a thread's flank cut back at a
    // rounding), not one it made; a short piece of such a free-form surface
    // can lie within the walk's tolerance of a cylinder or cone, and is left
    // as it is.
    const auto basis = [](const TopoDS_Face& face) {
      TopLoc_Location location;
      occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
      while (!surface.IsNull() && surface->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
        surface = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)->BasisSurface();
      }
      return surface.get();
    };
    std::vector<const Geom_Surface*> inputs;
    inputs.reserve(static_cast<std::size_t>(input.face_count()));
    for (int i = 0; i < input.face_count(); ++i) {
      inputs.push_back(basis(input.face(i)));
    }
    std::sort(inputs.begin(), inputs.end());
    const auto of_input = [&](const TopoDS_Face& face) {
      return input.face_index(face) >= 0 || std::binary_search(inputs.begin(), inputs.end(), basis(face));
    };
    const auto names_of = [&](const TopoDS_Face& face) {
      const int at = result.face_index(face);
      return at >= 0 ? trace_names(result.face_names(at)) : std::string("[]");
    };
    const bool trace = walked_trace_on();
    // A walked face exact within 1e-7 on a surface of its own (analytic_face)
    // that lies within kWalked[0] (the join's tolerance) on the exact surface
    // of a face of the same kind the dressup made beside it (the kernel's
    // analytic piece of the same blend): put on that surface, its seam
    // opposite its middle, as a face walked within kWalked[0], rather than
    // left to the conversion within 1e-7 on the surface recognized from its
    // own. mitcad#4927: a rounding along a circle came as two pieces of its
    // torus and a B-spline piece between them, exactly on that torus; the
    // torus recognized from the piece alone did not check valid on it (its
    // wire not closed, the face unorientable, with its seam at either
    // place), and the piece stayed a B-spline beside the rounding's torus
    // where the file has one torus face. On the piece's own torus, through
    // the walk's conversion (its edges on the circles where the torus
    // crosses the faces about its axis), the pieces are one surface, and the
    // dressup's join of faces on one surface makes them one face. None where
    // no such face lies beside it, and none for a chamfer's face (left to
    // that conversion as before: an exact piece of a bevel is joined as the
    // kernel's own exact bevels are, which this leaves as they were).
    const auto on_piece_beside = [&](const TopoDS_Face& face,
                                     const Canonical::Face& analytic) -> std::optional<Canonical::Face> {
      const int at = result.face_index(face);
      if (at >= 0) {
        for (const std::string& name : result.face_names(at)) {
          if (name.find(":chamfer(") != std::string::npos) {
            return std::nullopt;
          }
        }
      }
      TopLoc_Location location;
      occ::handle<Geom_Surface> own = BRep_Tool::Surface(face, location);
      if (!own.IsNull() && own->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
        own = occ::down_cast<Geom_RectangularTrimmedSurface>(own)->BasisSurface();
      }
      if (own.IsNull()) {
        return std::nullopt;
      }
      for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
        const int index = faces_of.FindIndex(edges.Current());
        if (index == 0) {
          continue;
        }
        for (const TopoDS_Shape& other : faces_of(index)) {
          const TopoDS_Face& beside = TopoDS::Face(other);
          if (other.IsSame(face) || of_input(beside) || !elementary(beside)) {
            continue;
          }
          const occ::handle<Geom_Surface> surface = global_surface(beside);
          if (surface.IsNull() || surface->DynamicType() != analytic.surface->DynamicType() ||
              !lies_on(face, surface, kWalked[0])) {
            continue;
          }
          // In the face's local frame (a copy: placing it may turn it).
          occ::handle<Geom_Surface> local = occ::down_cast<Geom_Surface>(surface->Copy());
          if (!location.IsIdentity()) {
            local = occ::down_cast<Geom_Surface>(local->Transformed(location.Transformation().Inverted()));
          }
          if (std::optional<Canonical::Face> on = placed(face, own, local, kWalked[0], true)) {
            on->exact = kWalked[0];
            if (trace) {
              std::fprintf(stderr,
                           "dressup-trace: walked face %s exact within 1e-7, put on the surface of %s beside it\n",
                           names_of(face).c_str(), names_of(beside).c_str());
            }
            return on;
          }
        }
      }
      return std::nullopt;
    };
    std::vector<int> changed;
    bool wider = false;
    for (int i = 0; i < result.face_count(); ++i) {
      // (Fits of hundreds of walked faces: stopped between them on a
      // cancel or the dressup's time limit, mitcad#5380.)
      throw_if_cancelled();
      const TopoDS_Face& face = result.face(i);
      if (of_input(face)) {
        // (A B-spline face made anew on an input face's surface, under the
        // trace: left as an input face the dressup only trimmed.)
        if (trace && input.face_index(face) < 0) {
          const occ::handle<Geom_Surface> own = BRep_Tool::Surface(face);
          if (!own.IsNull() && spline_surface(own)) {
            std::fprintf(stderr, "dressup-trace: walked face %s left: it lies on the surface of an input face\n",
                         names_of(face).c_str());
          }
        }
        continue;
      }
      // The axes of the faces beside it; a face that lies on the surface
      // of an input face beside it (a sliver the dressup left along an
      // edge of the bore it rounds) is left as it is: on that surface it
      // would be joined into the input face, its own name and the names of
      // the edges round it merged into that face's.
      std::vector<gp_Ax1> axes;
      std::string on_input;
      for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More() && on_input.empty(); edges.Next()) {
        const int index = faces_of.FindIndex(edges.Current());
        if (index == 0) {
          continue;
        }
        add_axes(faces_of(index), face, axes);
        for (const TopoDS_Shape& other : faces_of(index)) {
          const TopoDS_Face& beside = TopoDS::Face(other);
          if (!other.IsSame(face) && of_input(beside) && elementary(beside) &&
              lies_on(face, global_surface(beside), kWalked[sizeof(kWalked) / sizeof(kWalked[0]) - 1])) {
            on_input = names_of(beside);
            break;
          }
        }
      }
      if (!on_input.empty()) {
        if (trace) {
          std::fprintf(stderr, "dressup-trace: walked face %s left: it lies on the input face %s\n",
                       names_of(face).c_str(), on_input.c_str());
        }
        continue;
      }
      std::string why;
      if (std::optional<Canonical::Face> analytic = walked_face(face, axes, trace ? &why : nullptr)) {
        if (analytic->exact <= kExact) {
          if (std::optional<Canonical::Face> on = on_piece_beside(face, *analytic)) {
            analytic = on;
          }
        }
        wider = wider || analytic->exact > kExact;
        modification->faces.Bind(face, *analytic);
        changed.push_back(i);
      } else if (trace && !why.empty()) {
        std::fprintf(stderr, "dressup-trace: walked face %s left: %s\n", names_of(face).c_str(), why.c_str());
      }
    }
    if (!wider) {
      if (trace && !changed.empty()) {
        std::fprintf(stderr,
                     "dressup-trace: walked faces: none taken beyond 1e-7; %zu exact within it, left to that "
                     "conversion\n",
                     changed.size());
      }
      return nullptr;
    }
    // Pieces of a blend that the kernel started anew where the blend's
    // contact passes from one face of the body onto another (at an end of
    // the edge between them two other faces meet that do not lie on one
    // surface: a chamfer along a bore's edge crossing from one piece of a
    // thread's flank onto the next) stay apart, as the bodies the files
    // store keep them and as the join of faces on one surface keeps such
    // pieces of a rounding (face_join.hpp, mitcad#4542). Converted on their
    // own, two such pieces of one cone lie on one surface within the walk's
    // tolerance and could be joined, the face holding both pieces' names
    // and the edges round it renamed (a later rounding along the bore's
    // edge then named after the renamed edge): a converted face lying on a
    // piece beside it across such an edge (converted, or one the dressup
    // made analytic) keeps the kernel's surface, and so does that piece
    // where it was converted; but for pieces of one chamfer, which are put
    // on one surface and kept apart (below). Not where the contact runs on
    // past the vertex, a face only cut short there (contact_runs_on,
    // mitcad#4927: a ring's rounding at a wall's foot under a slot cut down
    // to its contact circle, the walked piece under the slot on the torus of
    // the pieces beside it, one face in the file).
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
    TopExp::MapShapesAndUniqueAncestors(result.occt(), TopAbs_VERTEX, TopAbs_FACE, faces_at);
    const auto one_surface = [](const TopoDS_Face& a, const TopoDS_Face& b) {
      if (!elementary(a) || !elementary(b)) {
        return false;
      }
      const occ::handle<Geom_Surface> on = global_surface(b);
      return global_surface(a)->DynamicType() == on->DynamicType() && lies_on(a, on, kWalked[0]);
    };
    const auto contact_changes = [&](const TopoDS_Edge& edge, const TopoDS_Face& a, const TopoDS_Face& b) {
      for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
        const int at = vertex.IsNull() ? 0 : faces_at.FindIndex(vertex);
        if (at == 0) {
          continue;
        }
        std::vector<TopoDS_Face> others;
        for (const TopoDS_Shape& other : faces_at(at)) {
          if (other.IsSame(a) || other.IsSame(b) ||
              std::any_of(others.begin(), others.end(), [&](const TopoDS_Face& f) { return f.IsSame(other); })) {
            continue;
          }
          others.push_back(TopoDS::Face(other));
        }
        bool apart = false;
        for (std::size_t p = 0; p < others.size() && !apart; ++p) {
          for (std::size_t q = p + 1; q < others.size() && !apart; ++q) {
            apart = !one_surface(others[p], others[q]);
          }
        }
        // (Not where the rounding's contact runs on past the vertex, a face
        // only cut short there: contact_runs_on, mitcad#4927.)
        if (apart && !contact_runs_on(faces_of, edge, a, b, vertex, kWalked[0])) {
          return true;
        }
        if (apart && trace) {
          std::fprintf(stderr, "dressup-trace: walked face %s: its contact runs on past a vertex of its edge with %s\n",
                       names_of(a).c_str(), names_of(b).c_str());
        }
      }
      return false;
    };
    const auto converted_global = [](const TopoDS_Face& face, const Canonical::Face& analytic) {
      TopLoc_Location at;
      BRep_Tool::Surface(face, at);
      occ::handle<Geom_Surface> surface = analytic.surface;
      if (!at.IsIdentity()) {
        surface = occ::down_cast<Geom_Surface>(surface->Transformed(at.Transformation()));
      }
      return surface;
    };
    // Two pieces of one chamfer feature (a name `…:chamfer(…)` of the same
    // feature on both faces): a bevel stays in the pieces the kernel made
    // it in (a rim's bevel in two pieces at the cylinder's seam, each
    // named after the contour's first edge, mitcad#3780); only the pieces
    // of a rounding are joined. The pieces of one chamfer are put on one
    // surface all the same, kept apart (below, mitcad#4927).
    const auto chamfer_features = [&](const TopoDS_Face& face) {
      std::vector<std::string> features;
      const int at = result.face_index(face);
      if (at >= 0) {
        for (const std::string& name : result.face_names(at)) {
          if (name.find(":chamfer(") != std::string::npos) {
            features.push_back(name.substr(0, name.find(':')));
          }
        }
      }
      return features;
    };
    const auto one_chamfer = [&](const TopoDS_Face& a, const TopoDS_Face& b) {
      const std::vector<std::string> fa = chamfer_features(a);
      const std::vector<std::string> fb = chamfer_features(b);
      return std::any_of(fa.begin(), fa.end(),
                         [&fb](const std::string& f) { return std::find(fb.begin(), fb.end(), f) != fb.end(); });
    };
    // Such pieces of one chamfer are not left on the kernel's surfaces: they
    // go on one surface (below: a piece onto the surface of the piece beside
    // it) and stay two faces, each named as the chamfer named it, marked on
    // the converted body so that the join of faces on one surface leaves
    // them apart (Shape::keep_apart; mitcad#4927: a rim's bevel the kernel
    // walked in two pieces at the cylinder's seam stayed two B-splines where
    // the file has the cone). By a name of each that the other does not
    // have.
    const auto own_name = [&](const TopoDS_Face& face, const TopoDS_Face& other) {
      const int at = result.face_index(face);
      const int other_at = result.face_index(other);
      if (at < 0 || other_at < 0) {
        return std::string();
      }
      const NameList& others = result.face_names(other_at);
      for (const std::string& name : result.face_names(at)) {
        if (std::find(others.begin(), others.end(), name) == others.end()) {
          return name;
        }
      }
      return std::string();
    };
    std::vector<std::array<std::string, 2>> chamfer_pieces;
    std::vector<int> apart;
    for (const int i : changed) {
      const TopoDS_Face& face = result.face(i);
      const Canonical::Face& analytic = modification->faces.Find(face);
      for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
        const int index = faces_of.FindIndex(edges.Current());
        if (index == 0) {
          continue;
        }
        for (const TopoDS_Shape& other : faces_of(index)) {
          const TopoDS_Face& beside = TopoDS::Face(other);
          if (other.IsSame(face) || of_input(beside)) {
            continue;
          }
          const Canonical::Face* converted = modification->faces.Seek(beside);
          occ::handle<Geom_Surface> surface;
          double within = analytic.exact;
          if (converted != nullptr) {
            surface = converted_global(beside, *converted);
            within = std::max(within, converted->exact);
          } else if (elementary(beside)) {
            surface = global_surface(beside);
          }
          if (surface.IsNull() || surface->DynamicType() != analytic.surface->DynamicType()) {
            continue;
          }
          const bool pieces = one_chamfer(face, beside);
          if ((!pieces && !contact_changes(TopoDS::Edge(edges.Current()), face, beside)) ||
              !lies_on(face, surface, within)) {
            continue;
          }
          if (pieces) {
            const std::string a = own_name(face, beside);
            const std::string b = own_name(beside, face);
            if (!a.empty() && !b.empty()) {
              if (std::none_of(chamfer_pieces.begin(), chamfer_pieces.end(),
                               [&](const std::array<std::string, 2>& p) { return p[0] == b && p[1] == a; })) {
                chamfer_pieces.push_back({a, b});
              }
              if (trace) {
                std::fprintf(stderr,
                             "dressup-trace: walked face %s: a piece of one chamfer with %s on one surface, both "
                             "put on it and kept apart\n",
                             names_of(face).c_str(), names_of(beside).c_str());
              }
              continue;
            }
          }
          apart.push_back(i);
          const int at_index = result.face_index(beside);
          if (converted != nullptr && at_index >= 0) {
            apart.push_back(at_index);
          }
          if (trace) {
            std::fprintf(stderr, "dressup-trace: walked face %s left: a piece apart from %s on one surface\n",
                         names_of(face).c_str(), names_of(beside).c_str());
          }
        }
      }
    }
    if (!apart.empty()) {
      std::vector<int> kept;
      wider = false;
      for (const int i : changed) {
        if (std::find(apart.begin(), apart.end(), i) != apart.end()) {
          modification->faces.UnBind(result.face(i));
          continue;
        }
        kept.push_back(i);
        wider = wider || modification->faces.Find(result.face(i)).exact > kExact;
      }
      changed = kept;
      if (!wider) {
        return nullptr;
      }
    }
    // A changed face onto the surface of a face beside it of the same kind
    // where its own lies on that within its tolerance: an unchanged face's
    // first (the kernel's exact surface: its analytic piece of a rim beside
    // the walked one), else a changed one's converted before it (the pieces
    // of a closed rim walked apart). Each piece fitted on its own lies a
    // little off the others, and the join of faces on one surface takes
    // only surfaces within 1e-6 of each other (face_join.hpp).
    std::vector<char> settled(static_cast<std::size_t>(result.face_count()), 0);
    for (const int i : changed) {
      const TopoDS_Face& face = result.face(i);
      Canonical::Face& analytic = modification->faces.ChangeFind(face);
      if (analytic.exact > kExact) {
        TopLoc_Location location;
        occ::handle<Geom_Surface> own = BRep_Tool::Surface(face, location);
        if (!own.IsNull() && own->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
          own = occ::down_cast<Geom_RectangularTrimmedSurface>(own)->BasisSurface();
        }
        bool snapped = false;
        std::string onto;
        for (int pass = 0; pass < 2 && !snapped && !own.IsNull(); ++pass) {
          for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More() && !snapped; edges.Next()) {
            const int index = faces_of.FindIndex(edges.Current());
            if (index == 0) {
              continue;
            }
            for (const TopoDS_Shape& other : faces_of(index)) {
              if (other.IsSame(face)) {
                continue;
              }
              const TopoDS_Face& beside = TopoDS::Face(other);
              const Canonical::Face* converted = modification->faces.Seek(beside);
              const int at_index = result.face_index(beside);
              const bool earlier = at_index >= 0 && settled[static_cast<std::size_t>(at_index)] != 0;
              occ::handle<Geom_Surface> surface;
              if (pass == 0 && converted == nullptr && elementary(beside) && !of_input(beside)) {
                surface = global_surface(beside);
              } else if (pass == 1 && converted != nullptr && earlier) {
                TopLoc_Location at;
                BRep_Tool::Surface(beside, at);
                surface = converted->surface;
                if (!at.IsIdentity()) {
                  surface = occ::down_cast<Geom_Surface>(surface->Transformed(at.Transformation()));
                }
              }
              if (surface.IsNull() || surface->DynamicType() != analytic.surface->DynamicType() ||
                  !lies_on(face, surface, analytic.exact)) {
                continue;
              }
              // In the face's local frame (a copy: placing it may turn it).
              occ::handle<Geom_Surface> local = occ::down_cast<Geom_Surface>(surface->Copy());
              if (!location.IsIdentity()) {
                local = occ::down_cast<Geom_Surface>(local->Transformed(location.Transformation().Inverted()));
              }
              // (A ring keeps the surface's seam along its own.)
              TopoDS_Edge seam;
              std::optional<Canonical::Face> on =
                  analytic.ring && seams_of(face, seam) == 1 ? ring_placed(face, seam, own, local, analytic.exact)
                                                             : placed(face, own, local, analytic.exact, true);
              if (on && on->ring == analytic.ring) {
                on->exact = analytic.exact;
                analytic = *on;
                snapped = true;
                onto = names_of(beside);
                break;
              }
            }
          }
        }
        if (trace) {
          std::fprintf(stderr, "dressup-trace: walked face %s taken as a %s within %g%s%s%s\n", names_of(face).c_str(),
                       analytic.surface->DynamicType()->Name(), analytic.exact,
                       analytic.ring ? ", a ring on its seam" : "", onto.empty() ? "" : ", on the surface of ",
                       onto.c_str());
        }
      }
      settled[static_cast<std::size_t>(i)] = 1;
    }
    // (A face the converted body is refused for keeps the kernel's surface,
    // the others are converted again; while one beyond 1e-7 is left.)
    ShapePtr out = modified_by_face(
        result, modification, changed, kExact, trace, "walked faces", [](const TopoDS_Face&) { return false; },
        [&] {
          return std::any_of(changed.begin(), changed.end(),
                             [&](int i) { return modification->faces.Find(result.face(i)).exact > kExact; });
        });
    // (The pieces of one chamfer on one surface, kept apart in the join.)
    if (out) {
      for (const std::array<std::string, 2>& pair : chamfer_pieces) {
        out->keep_apart(pair[0], pair[1]);
      }
    }
    if (trace && !out) {
      std::fprintf(stderr, "dressup-trace: walked faces left as they were\n");
    } else if (trace) {
      // (The volume before and after, for a conversion that turned a face
      // inside out or cut a ring the wrong way round: the whole body once
      // and the faces converted, mitcad#4916.)
      const double before = analysis::volume_properties(result.occt()).Mass();
      std::fprintf(stderr, "dressup-trace: walked faces converted: volume %.6f before, %.6f after\n", before,
                   before + volume_change(result.occt(), out->occt()));
    }
    return out;
  } catch (const Standard_Failure& failure) {
    // (Under the trace, so that a conversion stopped by the geometry
    // kernel's error does not pass without a word: mitcad#4927, a
    // rounding's walked piece beside its torus with no line of its own.)
    if (walked_trace_on()) {
      const char* message = failure.what();
      std::fprintf(stderr, "dressup-trace: walked faces left as they were: the geometry kernel failed (%s)\n",
                   message != nullptr ? message : "");
    }
    return nullptr;
  }
}

ShapePtr exact_surfaces(const Shape& result, const std::vector<ExactSurface>& faces, double exact,
                        std::string* refused) {
  // (mitcad#5958) What failed, for the caller's trace.
  const auto refuse = [&](const std::string& why) -> ShapePtr {
    if (refused != nullptr) {
      *refused = why;
    }
    return nullptr;
  };
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<Canonical> modification = new Canonical();
    modification->lines = exact;
    std::vector<int> changed;
    for (const ExactSurface& given : faces) {
      if (given.face < 0 || given.face >= result.face_count() || given.surface.IsNull() ||
          std::find(changed.begin(), changed.end(), given.face) != changed.end()) {
        return refuse("a face given is not one of the body's, or given twice");
      }
      const TopoDS_Face& face = result.face(given.face);
      const std::string names = trace_names(result.face_names(given.face));
      // (mitcad#5958) A tube's side on its one seam; any other face on none.
      TopoDS_Edge seam;
      if (seams_of(face, seam) != (given.around == Around::None ? 0 : 1)) {
        return refuse(names + " closes on another number of seams than given");
      }
      TopLoc_Location location;
      occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
      if (surface.IsNull()) {
        return refuse(names + " has no surface");
      }
      if (surface->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
        surface = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)->BasisSurface();
      }
      // The given surface in the face's local frame (a copy: placing it may
      // turn it round).
      const occ::handle<Geom_Surface> exact_surface =
          occ::down_cast<Geom_Surface>(given.surface->Transformed(location.Transformation().Inverted()));
      if (exact_surface.IsNull()) {
        return refuse(names + ": its surface could not be moved into the face's frame");
      }
      // The face's own surface lies on the given one, over the face.
      double u0 = 0.0;
      double u1 = 0.0;
      double v0 = 0.0;
      double v1 = 0.0;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      constexpr int kGrid = 6;
      for (int i = 0; i <= kGrid; ++i) {
        for (int j = 0; j <= kGrid; ++j) {
          const gp_Pnt point = surface->Value(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid);
          GeomAPI_ProjectPointOnSurf projection(point, exact_surface);
          if (projection.NbPoints() == 0 || projection.LowerDistance() > exact) {
            char text[128];
            std::snprintf(text, sizeof(text), " lies %.3g off its given surface (%.3g allowed)",
                          projection.NbPoints() == 0 ? -1.0 : projection.LowerDistance(), exact);
            return refuse(names + text);
          }
        }
      }
      // (A tube's side covers the whole period: the surface keeps its seam.)
      std::optional<Canonical::Face> on = placed(face, surface, exact_surface, exact, given.around == Around::None);
      if (!on) {
        return refuse(names + " could not be placed on its given surface (its middle off it, or no room for the "
                              "surface's seam)");
      }
      on->exact = exact;
      if (given.around != Around::None) {
        // (mitcad#5958) The period starts at the seam: its middle's
        // parameter round the tube on the new surface.
        const bool in_u = given.around == Around::U;
        if (!(in_u ? on->surface->IsUPeriodic() : on->surface->IsVPeriodic())) {
          return refuse(names + ": its surface does not repeat round the tube");
        }
        const BRepAdaptor_Curve along(seam);
        gp_Pnt middle = along.Value(0.5 * (along.FirstParameter() + along.LastParameter()));
        middle.Transform(location.Transformation().Inverted());
        GeomAPI_ProjectPointOnSurf projection(middle, on->surface);
        if (projection.NbPoints() == 0 || projection.LowerDistance() > 10.0 * exact) {
          return refuse(names + ": its seam lies off its surface");
        }
        double u = 0.0;
        double v = 0.0;
        projection.LowerDistanceParameters(u, v);
        on->around = given.around;
        on->window = in_u ? u : v;
      }
      modification->faces.Bind(face, *on);
      changed.push_back(given.face);
    }
    if (changed.empty()) {
      return refuse("no face given");
    }
    return modified(result, modification, changed, exact, refused);
  } catch (const Standard_Failure& failure) {
    const char* message = failure.what();
    return refuse(std::string("the geometry kernel failed (") + (message != nullptr ? message : "") + ")");
  }
}

namespace {

// Faces on a surface of revolution of a circle put on the same spindle
// torus, framed so that the torus' parameters are the revolution's with v
// moved by `shift`: each face's pcurves are its old ones moved by that,
// exactly, and its 3D curves stay. (Projected on the torus they would come
// out wrong: OCCT's projection of a circle on a torus takes a parallel past
// the axis, on the torus' inner part, for one of its outer part, at v = 0
// instead of near pi and half a turn round in u; mitcad#4048.)
class SpindleTori : public BRepTools_Modification {
public:
  struct Face {
    occ::handle<Geom_Surface> surface; // in the face's local frame
    double shift = 0.0;
  };
  ShapeData<Face> faces;

  bool NewSurface(const TopoDS_Face& F, occ::handle<Geom_Surface>& S, TopLoc_Location& L, double& Tol,
                  bool& RevWires, bool& RevFace) override {
    const Face* face = faces.Seek(F);
    if (face == nullptr) {
      return false;
    }
    BRep_Tool::Surface(F, L);
    S = face->surface;
    Tol = BRep_Tool::Tolerance(F);
    RevWires = false;
    RevFace = false;
    return true;
  }

  bool NewCurve(const TopoDS_Edge&, occ::handle<Geom_Curve>&, TopLoc_Location&, double&) override { return false; }

  bool NewPoint(const TopoDS_Vertex&, gp_Pnt&, double&) override { return false; }

  bool NewCurve2d(const TopoDS_Edge& E, const TopoDS_Face& F, const TopoDS_Edge&, const TopoDS_Face&,
                  occ::handle<Geom2d_Curve>& C, double& Tol) override {
    const Face* face = faces.Seek(F);
    if (face == nullptr) {
      return false;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> old = BRep_Tool::CurveOnSurface(E, F, first, last);
    if (old.IsNull()) {
      return false;
    }
    C = occ::down_cast<Geom2d_Curve>(old->Translated(gp_Vec2d(0.0, face->shift)));
    Tol = BRep_Tool::Tolerance(E);
    return !C.IsNull();
  }

  bool NewParameter(const TopoDS_Vertex&, const TopoDS_Edge&, double&, double&) override { return false; }

  GeomAbs_Shape Continuity(const TopoDS_Edge& E, const TopoDS_Face& F1, const TopoDS_Face& F2, const TopoDS_Edge&,
                           const TopoDS_Face&, const TopoDS_Face&) override {
    return BRep_Tool::Continuity(E, F1, F2);
  }
};

// The spindle torus `face` lies on (see spindle_tori), in the face's local
// frame, and the shift of its v from the face's surface's; none for any
// other face.
std::optional<SpindleTori::Face> spindle_torus(const TopoDS_Face& face) {
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    if (BRep_Tool::IsClosed(TopoDS::Edge(edges.Current()), face)) {
      return std::nullopt;
    }
  }
  TopLoc_Location location;
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  if (!surface.IsNull() && surface->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
    surface = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)->BasisSurface();
  }
  const occ::handle<Geom_SurfaceOfRevolution> revolution = occ::down_cast<Geom_SurfaceOfRevolution>(surface);
  if (revolution.IsNull()) {
    return std::nullopt;
  }
  occ::handle<Geom_Curve> meridian = revolution->BasisCurve();
  if (const occ::handle<Geom_TrimmedCurve> trimmed = occ::down_cast<Geom_TrimmedCurve>(meridian)) {
    meridian = trimmed->BasisCurve();
  }
  const occ::handle<Geom_Circle> circle = occ::down_cast<Geom_Circle>(meridian);
  if (circle.IsNull()) {
    return std::nullopt;
  }
  // The axis in the circle's plane, nearer its centre than its radius, the
  // centre off it (a sphere is left as it is). (Within 1e-9 rad: a sweep's
  // circle is turned with rounding; the points are checked below.)
  const gp_Circ circ = circle->Circ();
  const gp_Ax1 axis = revolution->Axis();
  if (std::abs(circ.Axis().Direction().Dot(axis.Direction())) > 1e-9 ||
      gp_Pln(circ.Location(), circ.Axis().Direction()).Distance(axis.Location()) > Precision::Confusion()) {
    return std::nullopt;
  }
  const gp_Lin line(axis);
  const double major = line.Distance(circ.Location());
  if (major <= Precision::Confusion() || major >= circ.Radius() - Precision::Confusion()) {
    return std::nullopt;
  }
  // The torus about the same axis, centred at the circle's centre's foot on
  // it, its x towards the circle's centre: its u is then the revolution's.
  // The circle's point at t lies at the angle `turn` + t (or `turn` - t when
  // the circle runs the other way round in the plane of x and the axis) from
  // x towards the axis' direction, which is the torus' v (in the other case
  // the torus' frame takes the axis reversed, an indirect one, so that its
  // v is t - `turn` and its normal still the revolution's).
  const gp_Pnt foot = ElCLib::Value(ElCLib::Parameter(line, circ.Location()), line);
  const gp_Dir z = axis.Direction();
  const gp_Dir x(gp_Vec(foot, circ.Location()));
  const gp_Dir xc = circ.XAxis().Direction();
  const gp_Dir yc = circ.YAxis().Direction();
  const double a = xc.Dot(x);
  const double b = xc.Dot(z);
  const double c = yc.Dot(x);
  const double d = yc.Dot(z);
  const double turn = std::atan2(b, a);
  gp_Ax3 frame(foot, z, x);
  double shift = turn;
  if (a * d - b * c < 0.0) {
    frame.ZReverse();
    shift = -turn;
  }
  const occ::handle<Geom_Surface> torus = new Geom_ToroidalSurface(frame, major, circ.Radius());
  // The face's middle at a v in [0, 2pi) (as the kernel's own tori have it).
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  shift -= 2.0 * kPi * std::floor(((v0 + v1) / 2.0 + shift) / (2.0 * kPi));
  // The same points at the same parameters, over the face.
  constexpr int kGrid = 6;
  for (int i = 0; i <= kGrid; ++i) {
    for (int j = 0; j <= kGrid; ++j) {
      const double u = u0 + (u1 - u0) * i / kGrid;
      const double v = v0 + (v1 - v0) * j / kGrid;
      if (surface->Value(u, v).Distance(torus->Value(u, v + shift)) > Precision::Confusion()) {
        return std::nullopt;
      }
    }
  }
  SpindleTori::Face out;
  out.surface = torus;
  out.shift = shift;
  return out;
}

} // namespace

ShapePtr spindle_tori(const Shape& shape, std::string* refused) {
  const auto refuse = [&](const std::string& why) {
    if (refused != nullptr) {
      *refused = why;
    }
    return ShapePtr();
  };
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<SpindleTori> modification = new SpindleTori();
    std::vector<int> changed;
    for (int i = 0; i < shape.face_count(); ++i) {
      if (std::optional<SpindleTori::Face> on = spindle_torus(shape.face(i))) {
        modification->faces.Bind(shape.face(i), *on);
        changed.push_back(i);
      }
    }
    if (changed.empty()) {
      return nullptr;
    }
    BRepTools_Modifier modifier(shape.occt(), modification);
    if (!modifier.IsDone()) {
      return refuse("the kernel did not rebuild the body with the torus");
    }
    for (const int i : changed) {
      if (!BRepCheck_Analyzer(modifier.ModifiedShape(shape.face(i))).IsValid()) {
        return refuse("a face on its torus does not check valid");
      }
    }
    std::vector<Shape::NamedFace> named;
    named.reserve(static_cast<std::size_t>(shape.face_count()));
    for (int i = 0; i < shape.face_count(); ++i) {
      named.push_back({modifier.ModifiedShape(shape.face(i)), shape.face_names(i)});
    }
    auto out = std::make_shared<Shape>(modifier.ModifiedShape(shape.occt()), named);
    if (out->face_count() != shape.face_count()) {
      return refuse("the body on the torus has another number of faces");
    }
    out->set_unified(shape.unified());
    out->copy_notes(shape);
    return out;
  } catch (const Standard_Failure& failure) {
    return refuse(std::string("the kernel failed: ") + failure.what());
  }
}

namespace {

// (mitcad#4392) Faces on a spindle torus put on the surface of revolution
// of its meridian circle about its axis, of the same parameters: the
// surfaces, and the pcurves as they are.
class SpindleRevolutions : public BRepTools_Modification {
public:
  ShapeData<occ::handle<Geom_Surface>> faces; // in the face's local frame

  bool NewSurface(const TopoDS_Face& F, occ::handle<Geom_Surface>& S, TopLoc_Location& L, double& Tol,
                  bool& RevWires, bool& RevFace) override {
    const occ::handle<Geom_Surface>* surface = faces.Seek(F);
    if (surface == nullptr) {
      return false;
    }
    BRep_Tool::Surface(F, L);
    S = *surface;
    Tol = BRep_Tool::Tolerance(F);
    RevWires = false;
    RevFace = false;
    return true;
  }

  bool NewCurve(const TopoDS_Edge&, occ::handle<Geom_Curve>&, TopLoc_Location&, double&) override { return false; }

  bool NewPoint(const TopoDS_Vertex&, gp_Pnt&, double&) override { return false; }

  bool NewCurve2d(const TopoDS_Edge& E, const TopoDS_Face& F, const TopoDS_Edge&, const TopoDS_Face&,
                  occ::handle<Geom2d_Curve>& C, double& Tol) override {
    if (faces.Seek(F) == nullptr) {
      return false;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> old = BRep_Tool::CurveOnSurface(E, F, first, last);
    if (old.IsNull()) {
      return false;
    }
    C = occ::down_cast<Geom2d_Curve>(old->Copy());
    Tol = BRep_Tool::Tolerance(E);
    return !C.IsNull();
  }

  bool NewParameter(const TopoDS_Vertex&, const TopoDS_Edge&, double&, double&) override { return false; }

  GeomAbs_Shape Continuity(const TopoDS_Edge& E, const TopoDS_Face& F1, const TopoDS_Face& F2, const TopoDS_Edge&,
                           const TopoDS_Face&, const TopoDS_Face&) override {
    return BRep_Tool::Continuity(E, F1, F2);
  }
};

// The surface of revolution of the same points at the same parameters as
// the spindle torus `face` lies on (in the face's local frame); none for
// any other face, and for a face closed on a seam.
occ::handle<Geom_Surface> spindle_revolution(const TopoDS_Face& face) {
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    if (BRep_Tool::IsClosed(TopoDS::Edge(edges.Current()), face)) {
      return nullptr;
    }
  }
  TopLoc_Location location;
  const occ::handle<Geom_ToroidalSurface> torus =
      occ::down_cast<Geom_ToroidalSurface>(BRep_Tool::Surface(face, location));
  if (torus.IsNull() || torus->MinorRadius() <= torus->MajorRadius()) {
    return nullptr;
  }
  // The torus' point at (u, v) is O + (R + r cos v)(cos u X + sin u Y) +
  // r sin v D (its frame's x, y and direction): the meridian circle in the
  // plane of X and D about O + R X, from X towards D, turned by u about
  // the axis X ^ Y (which takes X to Y, whether the frame is direct or not).
  const gp_Ax3 frame = torus->Position();
  const gp_Dir x = frame.XDirection();
  const gp_Dir d = frame.Direction();
  const gp_Pnt centre = frame.Location().Translated(gp_Vec(x) * torus->MajorRadius());
  const occ::handle<Geom_Circle> meridian = new Geom_Circle(gp_Ax2(centre, x ^ d, x), torus->MinorRadius());
  const occ::handle<Geom_Surface> revolution =
      new Geom_SurfaceOfRevolution(meridian, gp_Ax1(frame.Location(), x ^ frame.YDirection()));
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  constexpr int kGrid = 6;
  for (int i = 0; i <= kGrid; ++i) {
    for (int j = 0; j <= kGrid; ++j) {
      const double u = u0 + (u1 - u0) * i / kGrid;
      const double v = v0 + (v1 - v0) * j / kGrid;
      if (torus->Value(u, v).Distance(revolution->Value(u, v)) > Precision::Confusion()) {
        return nullptr;
      }
    }
  }
  return revolution;
}

} // namespace

ShapePtr spindle_revolutions(const Shape& shape) {
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<SpindleRevolutions> modification = new SpindleRevolutions();
    std::vector<int> changed;
    for (int i = 0; i < shape.face_count(); ++i) {
      if (const occ::handle<Geom_Surface> revolution = spindle_revolution(shape.face(i))) {
        modification->faces.Bind(shape.face(i), revolution);
        changed.push_back(i);
      }
    }
    if (changed.empty()) {
      return nullptr;
    }
    BRepTools_Modifier modifier(shape.occt(), modification);
    if (!modifier.IsDone()) {
      return nullptr;
    }
    for (const int i : changed) {
      if (!BRepCheck_Analyzer(modifier.ModifiedShape(shape.face(i))).IsValid()) {
        return nullptr;
      }
    }
    std::vector<Shape::NamedFace> named;
    named.reserve(static_cast<std::size_t>(shape.face_count()));
    for (int i = 0; i < shape.face_count(); ++i) {
      named.push_back({modifier.ModifiedShape(shape.face(i)), shape.face_names(i)});
    }
    auto out = std::make_shared<Shape>(modifier.ModifiedShape(shape.occt()), named);
    if (out->face_count() != shape.face_count()) {
      return nullptr;
    }
    out->set_unified(shape.unified());
    out->copy_notes(shape);
    return out;
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

occ::handle<Geom_Surface> spline_analytic(const occ::handle<Geom_Surface>& surface, double exact) {
  if (surface.IsNull() || !spline_surface(surface)) {
    return {};
  }
  GeomConvert_SurfToAnaSurf convert(surface);
  occ::handle<Geom_Surface> analytic = convert.ConvertToAnalytical(exact);
  if (analytic.IsNull() || !analytic->IsKind(STANDARD_TYPE(Geom_ElementarySurface)) || convert.Gap() > exact) {
    return {};
  }
  return analytic;
}

} // namespace mitcad::geometry::detail
