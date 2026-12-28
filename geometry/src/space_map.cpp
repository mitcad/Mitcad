// SPDX-License-Identifier: MIT
#include "space_map.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <Adaptor3d_Curve.hxx>
#include <Adaptor3d_CurveOnSurface.hxx>
#include <Adaptor3d_Surface.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepBuilderAPI_ModifyShape.hxx>
#include <BRepLib.hxx>
#include <BRepLib_ValidateEdge.hxx>
#include <BRepTools.hxx>
#include <BRepTools_Modification.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <GeomConvert_ApproxCurve.hxx>
#include <GeomConvert_ApproxSurface.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <OSD_Parallel.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <Standard_NotImplemented.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/cancel.hpp"

#include "history.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

// The map's derivative at a point (its columns the images of the axes'
// directions), by central differences.
struct Jacobian {
  gp_Vec x;
  gp_Vec y;
  gp_Vec z;

  gp_Vec of(const gp_Vec& v) const { return x * v.X() + y * v.Y() + z * v.Z(); }
  double determinant() const { return x.Dot(y.Crossed(z)); }
  // How much it lengthens a length at most, near enough.
  double stretch() const { return std::max({x.Magnitude(), y.Magnitude(), z.Magnitude()}); }
};

class Mapper {
public:
  Mapper(const SpaceMap& map, double step) : m_map(map), m_step(step) {}

  gp_Pnt point(const gp_Pnt& p) const { return m_map(p); }

  Jacobian jacobian(const gp_Pnt& p) const {
    const auto column = [&](const gp_Vec& axis) {
      const gp_Pnt ahead = m_map(p.Translated(axis * m_step));
      const gp_Pnt behind = m_map(p.Translated(axis * -m_step));
      return gp_Vec(behind, ahead) / (2.0 * m_step);
    };
    return {column(gp_Vec(1.0, 0.0, 0.0)), column(gp_Vec(0.0, 1.0, 0.0)), column(gp_Vec(0.0, 0.0, 1.0))};
  }

private:
  SpaceMap m_map;
  double m_step;
};

// A surface carried through the map, as OCCT's approximation evaluates it:
// its points mapped, its first derivatives by the map's derivative, its
// second by differences of those.
class MappedSurface : public Adaptor3d_Surface {
public:
  MappedSurface(const occ::handle<Geom_Surface>& surface, const Mapper* mapper, double u0, double u1, double v0,
                double v1, double hu, double hv)
      : m_surface(surface), m_inner(surface, u0, u1, v0, v1), m_mapper(mapper), m_u0(u0), m_u1(u1), m_v0(v0),
        m_v1(v1), m_hu(hu), m_hv(hv) {}

  occ::handle<Adaptor3d_Surface> ShallowCopy() const override {
    return new MappedSurface(m_surface, m_mapper, m_u0, m_u1, m_v0, m_v1, m_hu, m_hv);
  }
  double FirstUParameter() const override { return m_u0; }
  double LastUParameter() const override { return m_u1; }
  double FirstVParameter() const override { return m_v0; }
  double LastVParameter() const override { return m_v1; }
  GeomAbs_Shape UContinuity() const override { return m_inner.UContinuity(); }
  GeomAbs_Shape VContinuity() const override { return m_inner.VContinuity(); }
  int NbUIntervals(const GeomAbs_Shape s) const override { return m_inner.NbUIntervals(s); }
  int NbVIntervals(const GeomAbs_Shape s) const override { return m_inner.NbVIntervals(s); }
  void UIntervals(NCollection_Array1<double>& t, const GeomAbs_Shape s) const override { m_inner.UIntervals(t, s); }
  void VIntervals(NCollection_Array1<double>& t, const GeomAbs_Shape s) const override { m_inner.VIntervals(t, s); }
  occ::handle<Adaptor3d_Surface> UTrim(const double first, const double last, const double) const override {
    return new MappedSurface(m_surface, m_mapper, first, last, m_v0, m_v1, m_hu, m_hv);
  }
  occ::handle<Adaptor3d_Surface> VTrim(const double first, const double last, const double) const override {
    return new MappedSurface(m_surface, m_mapper, m_u0, m_u1, first, last, m_hu, m_hv);
  }
  bool IsUClosed() const override { return false; }
  bool IsVClosed() const override { return false; }
  bool IsUPeriodic() const override { return false; }
  bool IsVPeriodic() const override { return false; }
  double UResolution(const double r) const override { return m_inner.UResolution(r); }
  double VResolution(const double r) const override { return m_inner.VResolution(r); }
  GeomAbs_SurfaceType GetType() const override { return GeomAbs_OtherSurface; }

  gp_Pnt EvalD0(const double u, const double v) const override { return m_mapper->point(m_surface->Value(u, v)); }

  Geom_Surface::ResD1 EvalD1(const double u, const double v) const override {
    gp_Pnt p;
    gp_Vec du;
    gp_Vec dv;
    m_surface->D1(u, v, p, du, dv);
    const Jacobian j = m_mapper->jacobian(p);
    Geom_Surface::ResD1 result;
    result.Point = m_mapper->point(p);
    result.D1U = j.of(du);
    result.D1V = j.of(dv);
    return result;
  }

  Geom_Surface::ResD2 EvalD2(const double u, const double v) const override {
    const Geom_Surface::ResD1 here = EvalD1(u, v);
    const Geom_Surface::ResD1 u_ahead = EvalD1(u + m_hu, v);
    const Geom_Surface::ResD1 u_behind = EvalD1(u - m_hu, v);
    const Geom_Surface::ResD1 v_ahead = EvalD1(u, v + m_hv);
    const Geom_Surface::ResD1 v_behind = EvalD1(u, v - m_hv);
    Geom_Surface::ResD2 result;
    result.Point = here.Point;
    result.D1U = here.D1U;
    result.D1V = here.D1V;
    result.D2U = (u_ahead.D1U - u_behind.D1U) / (2.0 * m_hu);
    result.D2V = (v_ahead.D1V - v_behind.D1V) / (2.0 * m_hv);
    result.D2UV = (v_ahead.D1U - v_behind.D1U) / (2.0 * m_hv);
    return result;
  }

  Geom_Surface::ResD3 EvalD3(const double, const double) const override {
    throw Standard_NotImplemented("a mapped surface has no third derivatives");
  }

  gp_Vec EvalDN(const double u, const double v, const int nu, const int nv) const override {
    if (nu + nv == 1) {
      const Geom_Surface::ResD1 d1 = EvalD1(u, v);
      return nu == 1 ? d1.D1U : d1.D1V;
    }
    if (nu + nv == 2) {
      const Geom_Surface::ResD2 d2 = EvalD2(u, v);
      return nu == 2 ? d2.D2U : nv == 2 ? d2.D2V : d2.D2UV;
    }
    throw Standard_NotImplemented("a mapped surface has no third derivatives");
  }

private:
  occ::handle<Geom_Surface> m_surface;
  GeomAdaptor_Surface m_inner;
  const Mapper* m_mapper;
  double m_u0;
  double m_u1;
  double m_v0;
  double m_v1;
  double m_hu; // the steps of the second derivatives' differences
  double m_hv;
};

// A curve carried through the map, likewise.
class MappedCurve : public Adaptor3d_Curve {
public:
  MappedCurve(const occ::handle<Geom_Curve>& curve, const Mapper* mapper, double first, double last, double h)
      : m_curve(curve), m_inner(curve, first, last), m_mapper(mapper), m_first(first), m_last(last), m_h(h) {}

  occ::handle<Adaptor3d_Curve> ShallowCopy() const override {
    return new MappedCurve(m_curve, m_mapper, m_first, m_last, m_h);
  }
  double FirstParameter() const override { return m_first; }
  double LastParameter() const override { return m_last; }
  GeomAbs_Shape Continuity() const override { return m_inner.Continuity(); }
  int NbIntervals(const GeomAbs_Shape s) const override { return m_inner.NbIntervals(s); }
  void Intervals(NCollection_Array1<double>& t, const GeomAbs_Shape s) const override { m_inner.Intervals(t, s); }
  occ::handle<Adaptor3d_Curve> Trim(const double first, const double last, const double) const override {
    return new MappedCurve(m_curve, m_mapper, first, last, m_h);
  }
  bool IsClosed() const override { return false; }
  bool IsPeriodic() const override { return false; }
  double Resolution(const double r) const override { return m_inner.Resolution(r); }
  GeomAbs_CurveType GetType() const override { return GeomAbs_OtherCurve; }

  gp_Pnt EvalD0(const double t) const override { return m_mapper->point(m_curve->Value(t)); }

  Geom_Curve::ResD1 EvalD1(const double t) const override {
    gp_Pnt p;
    gp_Vec d;
    m_curve->D1(t, p, d);
    Geom_Curve::ResD1 result;
    result.Point = m_mapper->point(p);
    result.D1 = m_mapper->jacobian(p).of(d);
    return result;
  }

  Geom_Curve::ResD2 EvalD2(const double t) const override {
    const Geom_Curve::ResD1 here = EvalD1(t);
    const Geom_Curve::ResD1 ahead = EvalD1(t + m_h);
    const Geom_Curve::ResD1 behind = EvalD1(t - m_h);
    Geom_Curve::ResD2 result;
    result.Point = here.Point;
    result.D1 = here.D1;
    result.D2 = (ahead.D1 - behind.D1) / (2.0 * m_h);
    return result;
  }

  Geom_Curve::ResD3 EvalD3(const double) const override {
    throw Standard_NotImplemented("a mapped curve has no third derivatives");
  }

  gp_Vec EvalDN(const double t, const int n) const override {
    if (n == 1) {
      return EvalD1(t).D1;
    }
    if (n == 2) {
      return EvalD2(t).D2;
    }
    throw Standard_NotImplemented("a mapped curve has no third derivatives");
  }

private:
  occ::handle<Geom_Curve> m_curve;
  GeomAdaptor_Curve m_inner;
  const Mapper* m_mapper;
  double m_first;
  double m_last;
  double m_h;
};

// A face's surface in the shape's coordinates (its location applied).
occ::handle<Geom_Surface> placed_surface(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  if (surface.IsNull() || location.IsIdentity()) {
    return surface;
  }
  return occ::down_cast<Geom_Surface>(surface->Transformed(location.Transformation()));
}

// How far an edge's curves on `faces` lie off its curve at the same
// parameters, at most, by OCCT's exact check (both curves of a seam);
// `checked` false where a curve could not be checked.
double curves_apart(const TopoDS_Edge& edge, const NCollection_List<TopoDS_Shape>& faces, bool& checked) {
  double worst = 0.0;
  const occ::handle<Adaptor3d_Curve> reference = new BRepAdaptor_Curve(edge);
  for (const TopoDS_Shape& shape_face : faces) {
    const TopoDS_Face& face = TopoDS::Face(shape_face);
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    const bool seam = BRep_Tool::IsClosed(edge, face);
    for (const TopAbs_Orientation sense : {TopAbs_FORWARD, TopAbs_REVERSED}) {
      if (sense == TopAbs_REVERSED && !seam) {
        continue;
      }
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom2d_Curve> pcurve =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Oriented(sense)), face, first, last);
      if (pcurve.IsNull() || surface.IsNull()) {
        checked = false;
        continue;
      }
      const occ::handle<Adaptor3d_CurveOnSurface> on_surface = new Adaptor3d_CurveOnSurface(
          new Geom2dAdaptor_Curve(pcurve, first, last), new GeomAdaptor_Surface(surface));
      BRepLib_ValidateEdge validate(reference, on_surface, true);
      validate.SetExactMethod(true);
      validate.Process();
      if (validate.IsDone()) {
        worst = std::max(worst, validate.GetMaxDistance());
      } else {
        checked = false;
      }
    }
  }
  return worst;
}

// The edges SameParameter left not same-parameter whose curves all lie,
// by the exact check, within the tolerance the bend gave them, marked
// same-parameter (mitcad#5803). The bend's tolerance bounds how far apart
// they can lie (the old curves' distance, stretched, and the fits); an edge
// whose curves lay as far apart before the bend is not re-fitted by
// SameParameter, which then keeps it only where its tolerance is half as
// large again as the distance it samples. Returns how many were marked.
int mark_same_parameter(const TopoDS_Shape& shape) {
  int marked = 0;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edges;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of_edges);
  BRep_Builder builder;
  for (int i = 1; i <= faces_of_edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces_of_edges.FindKey(i));
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::SameParameter(edge) || !BRep_Tool::SameRange(edge)) {
      continue;
    }
    bool checked = true;
    const double apart = curves_apart(edge, faces_of_edges.FindFromIndex(i), checked);
    if (checked && apart <= BRep_Tool::Tolerance(edge)) {
      builder.SameParameter(edge, true);
      ++marked;
    }
  }
  return marked;
}

// A 2D curve through `exact` over [first, last] at the same parameters: a
// B-spline through its points at evenly spaced parameters, more of them
// until the surface's points of the two are within `tolerance`.
occ::handle<Geom2d_Curve> fitted(const std::function<gp_Pnt2d(double)>& exact, double first, double last,
                                 const occ::handle<Geom_Surface>& surface, double tolerance) {
  for (int n = 8; n <= 4096; n *= 2) {
    const occ::handle<NCollection_HArray1<gp_Pnt2d>> points = new NCollection_HArray1<gp_Pnt2d>(1, n + 1);
    const occ::handle<NCollection_HArray1<double>> params = new NCollection_HArray1<double>(1, n + 1);
    for (int i = 0; i <= n; ++i) {
      const double t = first + (last - first) * i / n;
      points->SetValue(i + 1, exact(t));
      params->SetValue(i + 1, t);
    }
    Geom2dAPI_Interpolate interpolate(points, params, false, 1.0e-12);
    interpolate.Perform();
    if (!interpolate.IsDone()) {
      return nullptr;
    }
    const occ::handle<Geom2d_BSplineCurve> curve = interpolate.Curve();
    double worst = 0.0;
    for (int i = 0; i < n; ++i) {
      const double t = first + (last - first) * (i + 0.5) / n;
      const gp_Pnt2d a = curve->Value(t);
      const gp_Pnt2d b = exact(t);
      worst = std::max(worst, surface->Value(a.X(), a.Y()).Distance(surface->Value(b.X(), b.Y())));
    }
    if (worst <= tolerance) {
      // Converted explicitly: GCC 13 (the Linux release's build root) does
      // not take the implicit handle conversion in a return.
      return occ::handle<Geom2d_Curve>(curve);
    }
  }
  return nullptr;
}

// `work` of each number below `count`, on all cores (mitcad#7461), each
// stopped as the calling thread's operation is; the error each ended with,
// null where it ended well.
std::vector<std::exception_ptr> each_on_all_cores(int count, const std::function<void(int)>& work) {
  std::vector<std::exception_ptr> errors(static_cast<std::size_t>(count));
  const CancelSource* source = cancel_source();
  OSD_Parallel::For(
      0, count,
      [&errors, &work, source](int i) {
        try {
          OCC_CATCH_SIGNALS
          std::optional<CancelScope> scope;
          if (source != nullptr) {
            scope.emplace(*source);
          }
          throw_if_cancelled();
          work(i);
        } catch (...) {
          errors[static_cast<std::size_t>(i)] = std::current_exception();
        }
      },
      count < 2);
  return errors;
}

// The images of a shape's faces, edges and vertices, for
// BRepTools_Modifier.
class Bend : public BRepTools_Modification {
public:
  Bend(const Mapper& mapper, const LaidFaces& laid, double tolerance, const LaidCurves& laid_curves = {})
      : m_mapper(mapper), m_laid(laid), m_laid_curves(laid_curves), m_tolerance(tolerance) {}

  // Every face's and edge's image; false where one cannot be made. Each is
  // fitted on its own, on all cores (mitcad#7461: the fits of a body of 178
  // spline faces, one after another, took 3.5 s of a wrap of 6 s): the tasks
  // only read the shape and the map, whose functions keep nothing between
  // their calls, and each writes its own image. The first face, then the
  // first edge in the shape's order that has none is the one said.
  bool prepare(const TopoDS_Shape& shape) {
    Bnd_Box box;
    BRepBndLib::Add(shape, box);
    if (box.IsVoid()) {
      return failed("the shape has no bounds", kNoExtent);
    }
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    // (The map is one to one over the shape: its derivative's sign is the
    // same everywhere there.)
    const double turn = m_mapper.jacobian(gp_Pnt((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0)).determinant();
    if (!(std::abs(turn) > 0.0)) {
      return failed("the map flattens space at the shape's middle", "the bend would flatten the body");
    }
    m_inside_out = turn < 0.0;
    ShapeMap all_faces;
    TopExp::MapShapes(shape, TopAbs_FACE, all_faces);
    std::vector<FaceImage> face_images(static_cast<std::size_t>(all_faces.Extent()));
    std::vector<std::optional<Unfit>> unfit(face_images.size());
    std::vector<std::exception_ptr> errors = each_on_all_cores(all_faces.Extent(), [&](int i) {
      const auto k = static_cast<std::size_t>(i);
      unfit[k] = fit_face(TopoDS::Face(all_faces.FindKey(i + 1)), face_images[k]);
    });
    if (!all_fitted(errors, unfit)) {
      return false;
    }
    for (std::size_t k = 0; k < face_images.size(); ++k) {
      m_faces.Bind(all_faces.FindKey(static_cast<int>(k) + 1), face_images[k]);
    }
    // Each edge's faces: its curves on them are its old ones (or fitted
    // within the tolerance on a laid face), so they lie off its new curve by
    // as much as those faces' new surfaces lie off the map's image.
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edges;
    TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of_edges);
    const auto faces_error = [&](const TopoDS_Shape& edge) {
      double worst = 0.0;
      if (const NCollection_List<TopoDS_Shape>* faces = faces_of_edges.Seek(edge)) {
        for (const TopoDS_Shape& face : *faces) {
          if (const FaceImage* image = m_faces.Seek(face)) {
            worst = std::max(worst, image->error);
          }
        }
      }
      return worst;
    };
    // How far the edge's curves on its faces lie off its curve at the same
    // parameters, at most, measured, and at least its tolerance
    // (mitcad#5803: a joined body's edge whose curve on a flat face lay off
    // its curve by a little more than its tolerance in places, so its bent
    // edge's tolerance fell short by some micrometres).
    const auto apart = [&](const TopoDS_Edge& edge) {
      double worst = BRep_Tool::Tolerance(edge);
      if (const NCollection_List<TopoDS_Shape>* faces = faces_of_edges.Seek(edge)) {
        bool checked = true;
        worst = std::max(worst, curves_apart(edge, *faces, checked));
      }
      return worst;
    };
    // The most the map lengthens lengths along the curve.
    const auto stretch_along = [&](const occ::handle<Geom_Curve>& curve, double first, double last) {
      double most = 0.0;
      for (int k = 0; k <= 8; ++k) {
        most = std::max(most, m_mapper.jacobian(curve->Value(first + (last - first) * k / 8.0)).stretch());
      }
      return most;
    };
    const auto fit_edge = [&](const TopoDS_Edge& edge, CurveImage& mapped) -> std::optional<Unfit> {
      TopLoc_Location location;
      double first = 0.0;
      double last = 0.0;
      occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
      if (curve.IsNull() || !(last > first)) {
        return Unfit{"an edge has no curve or no range", kNoCurve, edge};
      }
      if (!location.IsIdentity()) {
        curve = occ::down_cast<Geom_Curve>(curve->Transformed(location.Transformation()));
      }
      // An exact image with the same parameters where the caller knows one
      // (mitcad#5024: Wrap Body's lines along its axis).
      if (m_laid_curves) {
        if (const occ::handle<Geom_Curve> exact = m_laid_curves(curve); !exact.IsNull()) {
          mapped.curve = exact;
          mapped.stretch = stretch_along(curve, first, last);
          mapped.faces_error = faces_error(edge);
          mapped.apart = apart(edge);
          return std::nullopt;
        }
      }
      const occ::handle<MappedCurve> image =
          new MappedCurve(curve, &m_mapper, first, last, 1.0e-4 * (last - first));
      GeomConvert_ApproxCurve approximation(image, m_tolerance, GeomAbs_C1, 200, 11);
      if (!approximation.HasResult() || !(approximation.MaxError() <= std::max(10.0 * m_tolerance, 1.0e-5))) {
        return Unfit{std::string("an edge's curve could not be approximated (") +
                         (approximation.HasResult() ? "error " + std::to_string(approximation.MaxError())
                                                    : "no result") +
                         ", tolerance " + std::to_string(m_tolerance) + ")",
                     "an edge's bent curve could not be fitted closely enough", edge};
      }
      mapped.curve = approximation.Curve();
      mapped.error = approximation.MaxError();
      mapped.stretch = stretch_along(curve, first, last);
      mapped.faces_error = faces_error(edge);
      mapped.apart = apart(edge);
      return std::nullopt;
    };
    ShapeMap all_edges;
    TopExp::MapShapes(shape, TopAbs_EDGE, all_edges);
    std::vector<TopoDS_Edge> edges;
    for (int i = 1; i <= all_edges.Extent(); ++i) {
      const TopoDS_Edge& edge = TopoDS::Edge(all_edges.FindKey(i));
      if (!BRep_Tool::Degenerated(edge)) {
        edges.push_back(edge);
      }
    }
    std::vector<CurveImage> curve_images(edges.size());
    unfit.assign(edges.size(), std::nullopt);
    errors = each_on_all_cores(static_cast<int>(edges.size()), [&](int i) {
      const auto k = static_cast<std::size_t>(i);
      unfit[k] = fit_edge(edges[k], curve_images[k]);
    });
    if (!all_fitted(errors, unfit)) {
      return false;
    }
    for (std::size_t k = 0; k < edges.size(); ++k) {
      m_curves.Bind(edges[k], curve_images[k]);
    }
    return true;
  }

  bool NewSurface(const TopoDS_Face& F, occ::handle<Geom_Surface>& S, TopLoc_Location& L, double& Tol,
                  bool& RevWires, bool& RevFace) override {
    const FaceImage* image = m_faces.Seek(F);
    if (image == nullptr) {
      return false;
    }
    S = image->surface;
    L = TopLoc_Location();
    Tol = BRep_Tool::Tolerance(F) + image->error + m_tolerance;
    RevWires = image->turned;
    RevFace = image->reversed;
    return true;
  }

  bool NewCurve(const TopoDS_Edge& E, occ::handle<Geom_Curve>& C, TopLoc_Location& L, double& Tol) override {
    L = TopLoc_Location();
    if (BRep_Tool::Degenerated(E)) {
      C.Nullify();
      Tol = BRep_Tool::Tolerance(E) + m_tolerance;
      return true;
    }
    const CurveImage* image = m_curves.Seek(E);
    if (image == nullptr) {
      return false;
    }
    C = image->curve;
    // The edge's only tolerance (BRepTools_Modifier does not take
    // NewCurve2d's): its new curve and its curves on its faces' new surfaces
    // each lie within their fit of the map's images, which lie as far apart
    // as the old curves, stretched (mitcad#5803: without the faces' fit and
    // the old curves' measured distance, an edge whose curves SameParameter
    // could not reparametrize stayed not same-parameter, and the bent body
    // was invalid).
    Tol = image->apart * image->stretch + image->error + image->faces_error + 2.0 * m_tolerance;
    return true;
  }

  bool NewPoint(const TopoDS_Vertex& V, gp_Pnt& P, double& Tol) override {
    const gp_Pnt p = BRep_Tool::Pnt(V);
    P = m_mapper.point(p);
    Tol = BRep_Tool::Tolerance(V) * m_mapper.jacobian(p).stretch() + 4.0 * m_tolerance;
    return true;
  }

  bool NewCurve2d(const TopoDS_Edge& E, const TopoDS_Face& F, const TopoDS_Edge&, const TopoDS_Face&,
                  occ::handle<Geom2d_Curve>& C, double& Tol) override {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(E, F, first, last);
    if (pcurve.IsNull()) {
      return false;
    }
    Tol = BRep_Tool::Tolerance(E) + 2.0 * m_tolerance;
    const FaceImage* image = m_faces.Seek(F);
    if (image != nullptr && image->parameters) {
      // On a laid face: its points' parameters on the surface laid onto,
      // at the same parameters of the edge.
      const occ::handle<Geom_Surface> flat = placed_surface(F);
      const auto& parameters = image->parameters;
      C = fitted(
          [&](double t) {
            const gp_Pnt2d uv = pcurve->Value(t);
            return parameters(flat->Value(uv.X(), uv.Y()));
          },
          first, last, image->surface, m_tolerance);
      if (C.IsNull()) {
        // (Said in words by mapped_solid when the modifier stops on it.)
        failed("an edge could not be laid onto its face's surface", "an edge could not be laid onto its bent face", E);
        m_failure_places.push_back(F);
        throw Standard_Failure("an edge could not be laid onto its face's surface");
      }
      return true;
    }
    C = occ::down_cast<Geom2d_Curve>(pcurve->Copy());
    return true;
  }

  bool NewParameter(const TopoDS_Vertex& V, const TopoDS_Edge& E, double& P, double& Tol) override {
    if (BRep_Tool::Degenerated(E)) {
      return false;
    }
    P = BRep_Tool::Parameter(V, E);
    Tol = BRep_Tool::Tolerance(V) + 4.0 * m_tolerance;
    return true;
  }

  GeomAbs_Shape Continuity(const TopoDS_Edge& E, const TopoDS_Face& F1, const TopoDS_Face& F2, const TopoDS_Edge&,
                           const TopoDS_Face&, const TopoDS_Face&) override {
    return BRep_Tool::Continuity(E, F1, F2);
  }

private:
  struct FaceImage {
    occ::handle<Geom_Surface> surface;
    std::function<gp_Pnt2d(const gp_Pnt&)> parameters; // a laid face's
    bool reversed = false;
    // A laid face whose parameters the map turns over: its loops run the
    // other way round on the new surface and are reversed (and the face
    // with them, so that each edge keeps its sense in the shell).
    bool turned = false;
    double error = 0.0;
  };
  struct CurveImage {
    occ::handle<Geom_Curve> curve;
    double error = 0.0;
    double stretch = 1.0; // the most the map lengthens lengths along it
    double faces_error = 0.0; // the largest fit of its faces' new surfaces
    double apart = 0.0; // how far its old curves lie apart, at least its tolerance
  };

  // Why a face or an edge has no image, as failed() takes it.
  struct Unfit {
    std::string why;
    const char* words;
    TopoDS_Shape place;
  };

  // Whether every image was made, by what each one's work ended with: the
  // first error in their order is thrown, the first one without an image
  // said (failed).
  bool all_fitted(const std::vector<std::exception_ptr>& errors, const std::vector<std::optional<Unfit>>& unfit) {
    for (std::size_t k = 0; k < errors.size(); ++k) {
      if (errors[k]) {
        std::rethrow_exception(errors[k]);
      }
      if (unfit[k]) {
        return failed(unfit[k]->why, unfit[k]->words, unfit[k]->place);
      }
    }
    return true;
  }

  // The face's image; why there is none otherwise. (On several threads at
  // once: it changes nothing but `image`.)
  std::optional<Unfit> fit_face(const TopoDS_Face& face, FaceImage& image) const {
    const occ::handle<Geom_Surface> surface = placed_surface(face);
    if (surface.IsNull()) {
      return Unfit{"a face has no surface", kNoSurface, face};
    }
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    if (!(u1 > u0) || !(v1 > v0)) {
      return Unfit{"a face has no parameter range", kNoSurface, face};
    }
    std::optional<LaidFace> laid;
    if (m_laid) {
      laid = m_laid(face);
    }
    if (laid) {
      // A map that turns the parameters over (the new surface's normal
      // against the mapped one) turns the face over, and so does one that
      // turns space inside out.
      const double u = (u0 + u1) / 2.0;
      const double v = (v0 + v1) / 2.0;
      gp_Pnt p;
      gp_Vec du;
      gp_Vec dv;
      surface->D1(u, v, p, du, dv);
      const Jacobian j = m_mapper.jacobian(p);
      const gp_Vec mapped = j.of(du).Crossed(j.of(dv));
      gp_Vec normal = mapped;
      if (laid->parameters) {
        const gp_Pnt2d at = laid->parameters(p);
        gp_Pnt q;
        gp_Vec qu;
        gp_Vec qv;
        laid->surface->D1(at.X(), at.Y(), q, qu, qv);
        normal = qu.Crossed(qv);
      } else {
        laid->surface->D1(u, v, p, du, dv);
        normal = du.Crossed(dv);
      }
      if (!(std::abs(normal.Dot(mapped)) > 0.0)) {
        return Unfit{"a laid face's surface stands across the map's image of it",
                     "a flat face would stand across its bent place", face};
      }
      image.surface = laid->surface;
      image.parameters = laid->parameters;
      image.turned = normal.Dot(mapped) < 0.0;
      image.reversed = image.turned != m_inside_out;
      return std::nullopt;
    }
    // The face's parameters and a little round them (its curves on the
    // surface reach to its bounds), within the surface's own.
    const double mu = 1.0e-6 * (u1 - u0) + Precision::PConfusion();
    const double mv = 1.0e-6 * (v1 - v0) + Precision::PConfusion();
    double su0 = 0.0;
    double su1 = 0.0;
    double sv0 = 0.0;
    double sv1 = 0.0;
    surface->Bounds(su0, su1, sv0, sv1);
    u0 -= mu;
    u1 += mu;
    v0 -= mv;
    v1 += mv;
    if (!surface->IsUPeriodic()) {
      u0 = Precision::IsInfinite(su0) ? u0 : std::max(u0, su0);
      u1 = Precision::IsInfinite(su1) ? u1 : std::min(u1, su1);
    }
    if (!surface->IsVPeriodic()) {
      v0 = Precision::IsInfinite(sv0) ? v0 : std::max(v0, sv0);
      v1 = Precision::IsInfinite(sv1) ? v1 : std::min(v1, sv1);
    }
    const occ::handle<MappedSurface> mapped =
        new MappedSurface(surface, &m_mapper, u0, u1, v0, v1, 1.0e-4 * (u1 - u0), 1.0e-4 * (v1 - v0));
    GeomConvert_ApproxSurface approximation(mapped, m_tolerance, GeomAbs_C1, GeomAbs_C1, 11, 11, 100, 1);
    if (!approximation.HasResult() || !(approximation.MaxError() <= std::max(10.0 * m_tolerance, 1.0e-5))) {
      return Unfit{std::string("a face's surface could not be approximated (") +
                       (approximation.HasResult() ? "error " + std::to_string(approximation.MaxError())
                                                  : "no result") +
                       ", tolerance " + std::to_string(m_tolerance) + ", type " +
                       std::to_string(static_cast<int>(GeomAdaptor_Surface(surface).GetType())) + ")",
                   "a face's bent surface could not be fitted closely enough", face};
    }
    image.surface = approximation.Surface();
    image.error = approximation.MaxError();
    // The same parameters: the new normal is the map's of the old one,
    // turned over where the map turns space inside out.
    image.reversed = m_inside_out;
    return std::nullopt;
  }

  // The words of the steps that fail for want of geometry in the input.
  static constexpr const char* kNoExtent = "the body has no extent to bend";
  static constexpr const char* kNoCurve = "an edge of the body has no curve to bend";
  static constexpr const char* kNoSurface = "a face of the body has no surface to bend";

  // `why` for the trace and the detail, `words` for a person, the input's
  // face or edge it is about.
  bool failed(const std::string& why, const char* words, const TopoDS_Shape& place = TopoDS_Shape()) {
    m_failure = why;
    m_failure_words = words;
    m_failure_places.clear();
    if (!place.IsNull()) {
      m_failure_places.push_back(place);
    }
    return false;
  }

public:
  // Why prepare() failed, or why the modifier stopped on a curve that could
  // not be laid (NewCurve2d): the trace's text, the words, the input's
  // faces and edges it is about; empty otherwise.
  const std::string& failure() const { return m_failure; }
  const std::string& failure_words() const { return m_failure_words; }
  const std::vector<TopoDS_Shape>& failure_places() const { return m_failure_places; }

private:
  std::string m_failure;
  std::string m_failure_words;
  std::vector<TopoDS_Shape> m_failure_places;
  const Mapper& m_mapper;
  LaidFaces m_laid;
  LaidCurves m_laid_curves;
  double m_tolerance;
  bool m_inside_out = false;
  NCollection_DataMap<TopoDS_Shape, FaceImage, TopTools_ShapeMapHasher> m_faces;
  NCollection_DataMap<TopoDS_Shape, CurveImage, TopTools_ShapeMapHasher> m_curves;
};

// The steps of mapped_solid, on stderr (mitcad#1854: a wrapped emboss's
// bend that failed only in the Windows VM's run; diagnostics while it is
// looked into).
void trace(const std::string& what) {
  std::fprintf(stderr, "space map: %s\n", what.c_str());
  std::fflush(stderr);
}

// Whether MITCAD_LOG_TIMING (not `0`) asks for step times, as the model's
// evaluations are timed by it.
bool timing_on() {
  static const bool on = [] {
#if defined(_MSC_VER)
    // (std::getenv is C4996 there.)
    char* own = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&own, &length, "MITCAD_LOG_TIMING") != 0 || own == nullptr) {
      return false;
    }
    const std::string text(own);
    std::free(own);
#else
    const char* value = std::getenv("MITCAD_LOG_TIMING");
    const std::string text = value != nullptr ? value : "";
#endif
    return !text.empty() && text != "0";
  }();
  return on;
}

// The times of mapped_solid's steps, traced as each ends where they are
// asked for: "step <name>: 1.234 s" (mitcad#6594).
class StepTimes {
public:
  void ended(const char* name) {
    if (!timing_on()) {
      return;
    }
    const auto now = std::chrono::steady_clock::now();
    char text[96];
    std::snprintf(text, sizeof text, "step %s: %.3f s", name, std::chrono::duration<double>(now - m_start).count());
    trace(text);
    m_start = now;
  }

private:
  std::chrono::steady_clock::time_point m_start = std::chrono::steady_clock::now();
};

// What the checker finds wrong, by the kinds of sub-shapes and their
// statuses.
std::string check_report(const TopoDS_Shape& shape) {
  const BRepCheck_Analyzer analyzer(shape);
  std::string report;
  const TopAbs_ShapeEnum kinds[] = {TopAbs_VERTEX, TopAbs_EDGE, TopAbs_WIRE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID};
  for (const TopAbs_ShapeEnum kind : kinds) {
    for (TopExp_Explorer it(shape, kind); it.More() && report.size() < 2000; it.Next()) {
      const occ::handle<BRepCheck_Result> result = analyzer.Result(it.Current());
      if (result.IsNull()) {
        continue;
      }
      for (const BRepCheck_Status status : result->Status()) {
        if (status != BRepCheck_NoError) {
          report += std::to_string(static_cast<int>(kind)) + ":" + std::to_string(static_cast<int>(status)) + " ";
        }
      }
    }
  }
  return report.empty() ? "(no sub-shape status)" : report;
}

// The edges SameParameter left not same-parameter (their status is the
// faces', which check_report does not read): each one's length, tolerance
// and how far its curve on each face lies off its curve at the same
// parameters, with the kinds of the curve and the surface (mitcad#5803).
// The edges in `edges`, the first few.
std::string unsame_edges(const TopoDS_Shape& shape, std::vector<TopoDS_Shape>& edges) {
  std::string report;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edges;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of_edges);
  for (int i = 1; i <= faces_of_edges.Extent() && edges.size() < 3; ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces_of_edges.FindKey(i));
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::SameParameter(edge)) {
      continue;
    }
    edges.push_back(edge);
    const BRepAdaptor_Curve curve(edge);
    bool checked = true;
    const double apart = curves_apart(edge, faces_of_edges.FindFromIndex(i), checked);
    report += " [edge not same-parameter: length " + std::to_string(GCPnts_AbscissaPoint::Length(curve)) +
              ", tolerance " + std::to_string(BRep_Tool::Tolerance(edge)) + ", curve type " +
              std::to_string(static_cast<int>(curve.GetType())) + ", exactly apart " + std::to_string(apart) +
              (checked ? "" : " (not every curve checked)") + ", same range " +
              (BRep_Tool::SameRange(edge) ? "yes" : "no");
    for (const TopoDS_Shape& shape_face : faces_of_edges.FindFromIndex(i)) {
      const TopoDS_Face& face = TopoDS::Face(shape_face);
      double off = 0.0;
      const BRepAdaptor_Curve on_face(edge, face);
      for (int k = 0; k <= 22; ++k) {
        const double t = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 22.0;
        off = std::max(off, curve.Value(t).Distance(on_face.Value(t)));
      }
      report += "; off face (surface type " +
                std::to_string(static_cast<int>(BRepAdaptor_Surface(face, false).GetType())) + ") by " +
                std::to_string(off);
    }
    report += "]";
  }
  return report;
}

// The shape with each solid's material inside it: a solid turned where
// BRepLib::OrientClosedSolid finds it inside-out, the solids of a compound
// each so. OrientClosedSolid reverses the handle it is given, so the turned
// handles are put back (as orient_solids in brep_import.cpp does). The
// faces stay the same faces (IsSame), so their names are found in the
// result. (Not analysis::oriented_solids, which makes a compound of any
// shape.)
TopoDS_Shape material_inside(const TopoDS_Shape& shape) {
  if (shape.ShapeType() == TopAbs_SOLID) {
    TopoDS_Solid solid = TopoDS::Solid(shape);
    BRepLib::OrientClosedSolid(solid);
    return solid;
  }
  if (shape.ShapeType() != TopAbs_COMPOUND) {
    return shape;
  }
  BRep_Builder builder;
  TopoDS_Compound out;
  builder.MakeCompound(out);
  for (TopoDS_Iterator it(shape); it.More(); it.Next()) {
    builder.Add(out, material_inside(it.Value()));
  }
  return out;
}

// BRepBuilderAPI_ModifyShape's history over Bend's modification.
class Bending final : public BRepBuilderAPI_ModifyShape {
public:
  Bending(const TopoDS_Shape& shape, const occ::handle<BRepTools_Modification>& modification)
      : BRepBuilderAPI_ModifyShape(modification) {
    DoModif(shape);
  }
};

// The words of a modifier that stopped for another reason.
constexpr const char* kNotRebuilt = "its faces could not be rebuilt on their bent surfaces";

} // namespace

ShapePtr mapped_solid(const Shape& shape, const SpaceMap& map, const LaidFaces& laid, double tolerance,
                      const LaidCurves& curves, MapFailure* failure) {
  // Each failing step on stderr, and in `failure` where the caller wants it
  // (mitcad#5803: the stderr of the application on Windows is read by no
  // one, so a report there showed only that the bend failed).
  const auto failed = [&](const std::string& traced, const std::string& words,
                          const std::vector<TopoDS_Shape>& places = {}) -> ShapePtr {
    trace(traced);
    if (failure != nullptr) {
      failure->words = words;
      failure->detail = traced;
      failure->places = places;
    }
    return nullptr;
  };
  if (shape.occt().IsNull()) {
    return failed("no shape to bend", "there is no body to bend");
  }
  occ::handle<Bend> bend;
  try {
    OCC_CATCH_SIGNALS
    StepTimes times;
    Bnd_Box box;
    BRepBndLib::Add(shape.occt(), box);
    if (box.IsVoid()) {
      return failed("the shape to bend has no bounds", "the body has no extent to bend");
    }
    const double size = std::max(1.0, std::sqrt(box.SquareExtent()));
    const Mapper mapper(map, 1.0e-5 * size);
    bend = new Bend(mapper, laid, tolerance, curves);
    if (!bend->prepare(shape.occt())) {
      return failed("not prepared: " + bend->failure(), bend->failure_words(), bend->failure_places());
    }
    trace("prepared: " + std::to_string(shape.face_count()) + " faces, tolerance " + std::to_string(tolerance));
    times.ended("faces and edges fitted");
    Bending bending(shape.occt(), bend);
    if (!bending.IsDone() || bending.Shape().IsNull()) {
      // (Where it stopped on an edge that could not be laid, that is said.)
      return bend->failure_words().empty()
                 ? failed("the modifier failed", kNotRebuilt)
                 : failed("the modifier failed: " + bend->failure(), bend->failure_words(), bend->failure_places());
    }
    const TopoDS_Shape bent = bending.Shape();
    times.ended("shape rebuilt");
    BRepLib::SameParameter(bent, tolerance, true);
    times.ended("edges made same-parameter");
    if (const int marked = mark_same_parameter(bent); marked > 0) {
      trace("same-parameter within the bend's tolerance: " + std::to_string(marked) + " edges");
    }
    times.ended("same-parameter edges checked");
    BRepLib::UpdateTolerances(bent);
    // (The faces turned over as the map turns space; each solid's material
    // made sure to lie inside it. OrientClosedSolid turns the handle it is
    // given, so the turned solids make up the result.)
    const TopoDS_Shape result = material_inside(bent);
    times.ended("tolerances and orientation");
    const bool valid = is_valid(result);
    times.ended("result checked");
    if (!valid) {
      // The checker's first finding in the detail, and the input's face it
      // is about where it is one of the bent faces (check_report's statuses
      // of every sub-shape in the trace).
      std::string found;
      std::vector<TopoDS_Shape> places;
      if (const std::optional<CheckFinding> finding = check_finding(result)) {
        found = finding->text;
        const TopoDS_Shape face = finding->face();
        for (int i = 0; i < shape.face_count() && !face.IsNull(); ++i) {
          if (bending.ModifiedShape(shape.face(i)).IsSame(face)) {
            places.push_back(shape.face(i));
            break;
          }
        }
      }
      // The input's edges that stayed not same-parameter, as places too.
      std::vector<TopoDS_Shape> unsame;
      const std::string unsame_text = unsame_edges(result, unsame);
      if (!unsame.empty()) {
        for (TopExp_Explorer it(shape.occt(), TopAbs_EDGE); it.More(); it.Next()) {
          const TopoDS_Shape image = bending.ModifiedShape(it.Current());
          for (const TopoDS_Shape& edge : unsame) {
            if (image.IsSame(edge)) {
              places.push_back(it.Current());
            }
          }
        }
      }
      return failed("the result is not valid: " + check_report(result) + found + unsame_text,
                    "its bent faces do not make a valid body", places);
    }
    trace("built");
    FaceNamer namer(result);
    for (int i = 0; i < shape.face_count(); ++i) {
      const TopoDS_Shape image = bending.ModifiedShape(shape.face(i));
      for (const std::string& name : shape.face_names(i)) {
        namer.add(image, name);
      }
    }
    ShapePtr named = namer.shape();
    times.ended("names");
    return named;
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure& occt_failure) {
    // An edge that could not be laid onto its bent face (NewCurve2d) is said
    // so; any other failure of the modifier in general words.
    const bool unlaid = !bend.IsNull() && !bend->failure_words().empty();
    return failed(std::string("OCCT failed: ") + occt_failure.what(),
                  unlaid ? bend->failure_words() : std::string(kNotRebuilt),
                  unlaid ? bend->failure_places() : std::vector<TopoDS_Shape>());
  } catch (const std::exception& error) {
    trace(std::string("failed: ") + error.what());
    throw;
  }
}

} // namespace mitcad::geometry::detail
