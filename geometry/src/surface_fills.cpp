// SPDX-License-Identifier: MIT
#include "mitcad/geometry/surface_fills.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <iomanip>
#include <limits>
#include <map>
#include <memory>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <Adaptor3d_Curve.hxx>
#include <BRepAdaptor_CompCurve.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakeFilling.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElCLib.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAPI_ExtremaCurveCurve.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomConvert.hxx>
#include <GeomConvert_CompCurveToBSplineCurve.hxx>
#include <GeomFill_Gordon.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_Curve.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "loft_merge.hpp"
#include "mitcad/geometry/naming.hpp"
#include "sheet_edges.hpp"
#include "sheet_faces.hpp"
#include "spine.hpp"
#include "surface_polynomial.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// Stations along a chain: about one a millimetre, between these.
constexpr int kFewestStations = 16;
constexpr int kMostStations = 200;
// Rows across a rebuilt face.
constexpr int kRows = 16;

TopoDS_Shell shell_of(const TopoDS_Face& face) {
  TopoDS_Shell shell;
  BRep_Builder builder;
  builder.MakeShell(shell);
  builder.Add(shell, face);
  return shell;
}

ShapePtr one_face(const std::string& feature, const std::string& role, const TopoDS_Face& face) {
  return std::make_shared<Shape>(shell_of(face), std::vector<Shape::NamedFace>{{face, {face_name(feature, role)}}});
}

// A chain's edges joined into one wire, in order.
TopoDS_Wire wire_of(const Shape& body, const std::vector<int>& edges) {
  NCollection_List<TopoDS_Shape> list;
  for (const int e : edges) {
    list.Append(body.edge(e));
  }
  BRepBuilderAPI_MakeWire wire;
  wire.Add(list);
  if (!wire.IsDone()) {
    throw std::invalid_argument("the edges do not join into one chain");
  }
  // Every edge must be in it: a chain, not pieces.
  int count = 0;
  for (TopExp_Explorer it(wire.Wire(), TopAbs_EDGE); it.More(); it.Next()) {
    ++count;
  }
  if (count != static_cast<int>(edges.size())) {
    throw std::invalid_argument("the edges do not join into one chain");
  }
  return wire.Wire();
}

// A point of a chain and the face beside it there: `out` continues the
// face across the chain (unit), `normal` is the face's (its orientation
// applied) and `curvature` the face's normal curvature along `out`.
struct Station {
  gp_Pnt point;
  gp_Vec out;
  gp_Vec normal;
  double curvature = 0.0;
};

// A chain of a body's edges and, for each edge, the face beside it (-1
// where none is needed or known).
struct Chain {
  ShapePtr body; // a working copy: the chain's edges are its
  TopoDS_Wire wire;
  std::map<int, int> face_of; // edge index -> face index
  double length = 0.0;
};

Chain chain_of(const EdgeChain& input, bool faces_needed, const char* what) {
  if (input.body == nullptr) {
    throw std::invalid_argument(std::string(what) + ": no body");
  }
  Chain chain;
  chain.body = detail::working_copy(*input.body);
  const Shape& body = *chain.body;
  const std::vector<int> edges = detail::sheet_edges(body, input.edges, input.openings);
  chain.wire = wire_of(body, edges);
  int face = -1;
  if (!input.face.empty()) {
    const std::vector<int> found = detail::resolve_faces(body, {input.face}, "face");
    if (found.size() != 1) {
      throw std::invalid_argument(face_error(input.face, std::string(what) + ": the face is not one face",
                                             std::string(what) + ": face " + input.face + " is not one face"));
    }
    face = found.front();
  }
  const detail::EdgeFaces edge_faces(body);
  for (const int e : edges) {
    const std::vector<int> beside = edge_faces.at(e);
    int f = -1;
    if (face >= 0) {
      if (std::find(beside.begin(), beside.end(), face) == beside.end()) {
        throw std::invalid_argument(
            placed_error(std::string(what) + ": the face is not beside an edge of the chain",
                         std::string(what) + ": face " + input.face + " is not beside edge " + body.edge_name(e),
                         {face_place(input.face), edge_place(body.edge_name(e))}));
      }
      f = face;
    } else if (beside.size() == 1) {
      f = beside.front();
    } else if (faces_needed) {
      const std::string why = " lies between two faces; name the face beside the chain";
      throw std::invalid_argument(edge_error(body.edge_name(e), std::string(what) + ": an edge" + why,
                                             std::string(what) + ": edge " + body.edge_name(e) + why));
    }
    chain.face_of[e] = f;
  }
  const BRepAdaptor_CompCurve curve(chain.wire);
  chain.length = GCPnts_AbscissaPoint::Length(curve);
  if (!(chain.length > 0.0)) {
    throw std::invalid_argument(std::string(what) + ": the chain has no length");
  }
  return chain;
}

// The station at curve parameter `param` of the chain's wire.
Station station_at(const Chain& chain, const BRepAdaptor_CompCurve& curve, double param, bool with_face) {
  Station s;
  s.point = curve.Value(param);
  if (!with_face) {
    return s;
  }
  TopoDS_Edge edge;
  double on_edge = 0.0;
  curve.Edge(param, edge, on_edge);
  const int e = chain.body->edge_index(edge);
  const auto found = chain.face_of.find(e);
  if (found == chain.face_of.end() || found->second < 0) {
    throw std::invalid_argument("a chain's edge has no face beside it");
  }
  const TopoDS_Face& face = chain.body->face(found->second);
  s.out = gp_Vec(detail::across_edge(edge, face, on_edge));
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
  if (pcurve.IsNull()) {
    throw std::runtime_error("an edge has no curve on its face");
  }
  const gp_Pnt2d uv = pcurve->Value(on_edge);
  const BRepAdaptor_Surface surface(face);
  gp_Pnt p;
  gp_Vec du, dv, duu, dvv, duv;
  surface.D2(uv.X(), uv.Y(), p, du, dv, duu, dvv, duv);
  gp_Vec normal = du.Crossed(dv);
  if (normal.Magnitude() < 1.0e-12) {
    throw std::runtime_error("a face has no normal at a chain's edge");
  }
  normal.Normalize();
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  s.normal = normal;
  // out = a du + b dv; its normal curvature from the second derivatives.
  const double e11 = du.Dot(du);
  const double e12 = du.Dot(dv);
  const double e22 = dv.Dot(dv);
  const double det = e11 * e22 - e12 * e12;
  if (std::abs(det) > 1.0e-18) {
    const double r1 = s.out.Dot(du);
    const double r2 = s.out.Dot(dv);
    const double a = (r1 * e22 - r2 * e12) / det;
    const double b = (r2 * e11 - r1 * e12) / det;
    const gp_Vec second = duu * (a * a) + duv * (2.0 * a * b) + dvv * (b * b);
    s.curvature = second.Dot(normal);
  }
  return s;
}

bool closed(const Chain& chain) { return BRep_Tool::IsClosed(chain.wire); }

// `count + 1` stations at equal steps of length along the chain from the
// fraction `start` of its length, the other way when `reverse` (an open
// chain run back starts at 1; a closed one wraps round).
std::vector<Station> stations(const Chain& chain, int count, bool with_face, double start = 0.0,
                              bool reverse = false) {
  const BRepAdaptor_CompCurve curve(chain.wire);
  const double first = curve.FirstParameter();
  const bool wraps = closed(chain);
  std::vector<Station> result;
  for (int i = 0; i <= count; ++i) {
    const double step = static_cast<double>(i) / count;
    double fraction = reverse ? start - step : start + step;
    if (wraps) {
      fraction -= std::floor(fraction);
      if (i == count) {
        // Back where it started.
        fraction = start - std::floor(start);
      }
    }
    fraction = std::clamp(fraction, 0.0, 1.0);
    const double param = fraction <= 0.0   ? first
                         : fraction >= 1.0 ? curve.LastParameter()
                                           : GCPnts_AbscissaPoint(curve, chain.length * fraction, first).Parameter();
    result.push_back(station_at(chain, curve, param, with_face));
  }
  return result;
}

int station_count(double length) {
  return std::clamp(static_cast<int>(std::ceil(length)), kFewestStations, kMostStations);
}

// Curves through each row of points at the same parameters (so the same
// knots), periodic with the first point not repeated at the end.
std::vector<occ::handle<Geom_BSplineCurve>> interpolate_rows(const std::vector<std::vector<gp_Pnt>>& rows,
                                                             const std::vector<double>& params, bool periodic,
                                                             const std::vector<std::pair<gp_Vec, gp_Vec>>& ends = {}) {
  std::vector<occ::handle<Geom_BSplineCurve>> curves;
  for (std::size_t r = 0; r < rows.size(); ++r) {
    const std::vector<gp_Pnt>& row = rows[r];
    const int n = static_cast<int>(row.size());
    auto points = new NCollection_HArray1<gp_Pnt>(1, n);
    for (int i = 0; i < n; ++i) {
      points->SetValue(i + 1, row[static_cast<std::size_t>(i)]);
    }
    const int np = periodic ? n + 1 : n;
    auto parameters = new NCollection_HArray1<double>(1, np);
    for (int i = 0; i < np; ++i) {
      parameters->SetValue(i + 1, params[static_cast<std::size_t>(i)]);
    }
    GeomAPI_Interpolate interpolate(points, parameters, periodic, 1.0e-9);
    if (!ends.empty()) {
      interpolate.Load(ends[r].first, ends[r].second, false);
    }
    interpolate.Perform();
    if (!interpolate.IsDone()) {
      throw std::runtime_error("points along the chain could not be interpolated");
    }
    curves.push_back(interpolate.Curve());
  }
  return curves;
}

// The tensor surface of rows of control curves (same knots) as poles
// across, with the given knots across.
occ::handle<Geom_BSplineSurface> surface_of(const std::vector<occ::handle<Geom_BSplineCurve>>& rows,
                                            const NCollection_Array1<double>& vknots,
                                            const NCollection_Array1<int>& vmults, int vdegree) {
  const occ::handle<Geom_BSplineCurve>& first = rows.front();
  const int nu = first->NbPoles();
  const int nv = static_cast<int>(rows.size());
  NCollection_Array2<gp_Pnt> poles(1, nu, 1, nv);
  for (int j = 0; j < nv; ++j) {
    const occ::handle<Geom_BSplineCurve>& row = rows[static_cast<std::size_t>(j)];
    if (row->NbPoles() != nu || row->Degree() != first->Degree()) {
      throw std::runtime_error("the rows of a fitted surface do not match");
    }
    for (int i = 1; i <= nu; ++i) {
      poles(i, j + 1) = row->Pole(i);
    }
  }
  return new Geom_BSplineSurface(poles, first->Knots(), vknots, first->Multiplicities(), vmults, first->Degree(),
                                 vdegree, first->IsPeriodic(), false);
}

TopoDS_Face face_of(const occ::handle<Geom_Surface>& surface) {
  BRepBuilderAPI_MakeFace make(surface, 1.0e-7);
  if (!make.IsDone()) {
    throw std::runtime_error("the surface makes no face");
  }
  return make.Face();
}

// --- Blend Surface

ShapePtr blend(const std::string& feature, const BlendEnd& from, const BlendEnd& to, bool reverse_pairing) {
  const bool from_faces = from.continuity != Continuity::G0;
  const bool to_faces = to.continuity != Continuity::G0;
  const Chain a = chain_of(from.chain, from_faces, "blend surface");
  const Chain b = chain_of(to.chain, to_faces, "blend surface");
  if (closed(a) != closed(b)) {
    throw std::invalid_argument("blend surface: one chain is closed and the other is not");
  }
  const bool periodic = closed(a);
  const int n = station_count(std::max(a.length, b.length));
  const std::vector<Station> sa = stations(a, n, from_faces);
  std::vector<Station> sb;
  if (periodic) {
    // Start the second chain nearest the first's start, running the way
    // the first does.
    const std::vector<Station> fine = stations(b, 4 * n, false);
    std::size_t nearest = 0;
    for (std::size_t i = 1; i < fine.size(); ++i) {
      if (fine[i].point.Distance(sa.front().point) < fine[nearest].point.Distance(sa.front().point)) {
        nearest = i;
      }
    }
    const double start = static_cast<double>(nearest) / (4 * n);
    const std::vector<Station> ahead = stations(b, n, false, start, false);
    const std::size_t q = static_cast<std::size_t>(n / 4);
    const bool reverse = ahead[q].point.Distance(sa[q].point) >
                         stations(b, n, false, start, true)[q].point.Distance(sa[q].point);
    sb = stations(b, n, to_faces, start, reverse);
  } else {
    const std::vector<Station> ends = stations(b, 1, false);
    const double same = sa.front().point.Distance(ends[0].point) + sa.back().point.Distance(ends[1].point);
    const double crossed = sa.front().point.Distance(ends[1].point) + sa.back().point.Distance(ends[0].point);
    // Reverse Edge Pairing (mitcad#3464) meets the other corners: the
    // nearer pair can twist a G1 bridge between ends turned against each
    // other. Each station keeps its own face's data either way.
    const bool back = (crossed < same) != reverse_pairing;
    sb = back ? stations(b, n, to_faces, 1.0, true) : stations(b, n, to_faces);
  }
  const bool quintic = from.continuity == Continuity::G2 || to.continuity == Continuity::G2;
  const int degree = quintic ? 5 : 3;
  const int count = periodic ? n : n + 1; // a closed chain's last station is its first
  std::vector<std::vector<gp_Pnt>> rows(static_cast<std::size_t>(degree + 1),
                                        std::vector<gp_Pnt>(static_cast<std::size_t>(count)));
  for (int i = 0; i < count; ++i) {
    const Station& p = sa[static_cast<std::size_t>(i)];
    const Station& q = sb[static_cast<std::size_t>(i)];
    const gp_Vec chord(p.point, q.point);
    const double length = chord.Magnitude();
    const gp_Vec t0 = from_faces ? p.out * (length * (1.0 + from.bulge)) : chord;
    const gp_Vec t1 = to_faces ? -q.out * (length * (1.0 + to.bulge)) : chord;
    const gp_Vec a0 = from.continuity == Continuity::G2 ? p.normal * (p.curvature * t0.SquareMagnitude()) : gp_Vec();
    const gp_Vec a1 = to.continuity == Continuity::G2 ? q.normal * (q.curvature * t1.SquareMagnitude()) : gp_Vec();
    const auto at = [&](int k) -> gp_Pnt& { return rows[static_cast<std::size_t>(k)][static_cast<std::size_t>(i)]; };
    if (quintic) {
      at(0) = p.point;
      at(1) = p.point.Translated(t0 / 5.0);
      at(2) = p.point.Translated(t0 * 0.4 + a0 / 20.0);
      at(3) = q.point.Translated(-t1 * 0.4 + a1 / 20.0);
      at(4) = q.point.Translated(-t1 / 5.0);
      at(5) = q.point;
    } else {
      at(0) = p.point;
      at(1) = p.point.Translated(t0 / 3.0);
      at(2) = q.point.Translated(-t1 / 3.0);
      at(3) = q.point;
    }
  }
  std::vector<double> params;
  for (int i = 0; i <= n; ++i) {
    params.push_back(static_cast<double>(i) / n);
  }
  const std::vector<occ::handle<Geom_BSplineCurve>> curves = interpolate_rows(rows, params, periodic);
  NCollection_Array1<double> vknots(1, 2);
  vknots(1) = 0.0;
  vknots(2) = 1.0;
  NCollection_Array1<int> vmults(1, 2);
  vmults(1) = degree + 1;
  vmults(2) = degree + 1;
  return one_face(feature, "blend", face_of(surface_of(curves, vknots, vmults, degree)));
}

// --- Boundary Surface

// A big planar face on the plane, holding the wire's box.
TopoDS_Face plane_face(const gp_Pln& plane, const TopoDS_Shape& around) {
  Bnd_Box box;
  BRepBndLib::Add(around, box);
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  const double size = 10.0 * gp_Pnt(x0, y0, z0).Distance(gp_Pnt(x1, y1, z1)) +
                      plane.Location().Distance(gp_Pnt((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2)) + 100.0;
  return BRepBuilderAPI_MakeFace(plane, -size, size, -size, size).Face();
}

// The order of a filling's constraint along an edge. The filling hands its
// GeomAbs_Shape on as the plate's order, 0 (G0), 1 (G1) or 2 (G2)
// (BRepFill_CurveConstraint refuses anything over 2 with "The continuity
// is not G0 G1 or G2"), so G2 is the enumerator of value 2, GeomAbs_C1,
// not GeomAbs_G2 (3): every G2 edge of a boundary loop was refused so
// (mitcad#4146).
GeomAbs_Shape order_of(Continuity continuity) {
  switch (continuity) {
  case Continuity::G1:
    return GeomAbs_G1;
  case Continuity::G2:
    return GeomAbs_C1;
  case Continuity::G0:
    break;
  }
  return GeomAbs_C0;
}

std::vector<TopoDS_Edge> wire_edges(const TopoDS_Wire& wire) {
  std::vector<TopoDS_Edge> edges;
  for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
    edges.push_back(it.Current());
  }
  return edges;
}

// The model joins a loop's chains of sketch curves (one per sketch, or
// more) where their ends lie within its join tolerance of those ends
// (boundary_surface.rs, `loop_order`; `curves::join_tolerance_of` in
// core/model-base/src/curves.rs, mitcad#3563): 1e-6 of the diagonal of the
// box round them (at least 1 mm) plus 1e-11 of their distance from the
// origin, but never less than 1e-6 of their largest coordinate (at least
// 1e-6 mm) up to 0.01 mm. The filling joins the edges it is given where
// their ends lie within both end vertices' tolerances, 1e-7 mm on fresh
// edges. Each chain's two ends get the model's tolerance, so that chains
// of two sketches whose ends lie apart by less still close one loop and
// the face's edges share their corners (mitcad#2220); 215 km from the
// origin a share of the coordinates alone was 215 mm round each corner of
// a 10 mm loop. The wires are the fill's own, made from the curves.
void join_within_model_tolerance(const std::vector<TopoDS_Wire>& wires) {
  std::vector<TopoDS_Vertex> ends;
  double largest = 1.0;
  double farthest = 0.0;
  Bnd_Box box;
  for (const TopoDS_Wire& wire : wires) {
    if (wire.IsNull()) {
      continue;
    }
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(wire, first, last);
    for (const TopoDS_Vertex& end : {first, last}) {
      if (end.IsNull()) {
        continue;
      }
      const gp_Pnt p = BRep_Tool::Pnt(end);
      largest = std::max({largest, std::abs(p.X()), std::abs(p.Y()), std::abs(p.Z())});
      farthest = std::max(farthest, p.Distance(gp_Pnt(0.0, 0.0, 0.0)));
      box.Add(p);
      ends.push_back(end);
    }
  }
  if (ends.empty()) {
    return;
  }
  // The box of points only, without the gap OCCT adds round shapes.
  const double size = box.CornerMin().Distance(box.CornerMax());
  const double by_size = 1.0e-6 * std::max(1.0, size) + 1.0e-11 * farthest;
  const double tolerance = std::max(by_size, std::min(1.0e-6 * largest, 0.01));
  BRep_Builder builder;
  for (const TopoDS_Vertex& end : ends) {
    builder.UpdateVertex(end, tolerance);
  }
}

// --- A loop's guide curves (mitcad#2526)

// An edge of a guide curve and how agents read it: "guide curve 2 (c5)"
// (1-based, in the order given).
struct GuideEdge {
  TopoDS_Edge edge;
  std::string label;
};

// A length for agents: "0.0345 mm".
std::string gap_text(double value) {
  std::ostringstream out;
  out << std::setprecision(4) << value << " mm";
  return out.str();
}

// The edges of the guides, each curve made an edge of its own (the
// curves of a guide need not join).
std::vector<GuideEdge> guide_edges(const std::vector<BoundaryCurve>& guides) {
  std::vector<GuideEdge> edges;
  for (std::size_t i = 0; i < guides.size(); ++i) {
    for (const PathCurve& piece : guides[i].curves) {
      const TopoDS_Wire wire = detail::path_wire(Path{piece});
      std::string label = "guide curve " + std::to_string(i + 1);
      if (!piece.name.empty()) {
        label += " (" + piece.name + ")";
      }
      for (const TopoDS_Edge& edge : wire_edges(wire)) {
        edges.push_back({edge, label});
      }
    }
  }
  return edges;
}

// Refuses a guided fill whose face does not run through a guide within
// kGuideTolerance (points along each guide measured to the face, its
// trimmed extent: a guide outside the loop is missed too) or lies farther
// than that from the loop (`loop_gap`, the largest gap of an edge of the
// face from its surface).
void check_guided(const TopoDS_Face& face, const std::vector<GuideEdge>& guides, double loop_gap) {
  if (loop_gap > kGuideTolerance) {
    throw std::invalid_argument(
        placed_error("boundary surface: the surface through the guide curves does not follow the loop closely "
                     "enough",
                     "boundary surface: the face through the guide curves lies " + gap_text(loop_gap) +
                         " off the loop's curves, more than " + gap_text(kGuideTolerance)));
  }
  constexpr int kSteps = 24;
  for (const GuideEdge& guide : guides) {
    const BRepAdaptor_Curve curve(guide.edge);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    double worst = 0.0;
    gp_Pnt at;
    std::vector<ErrorPlace> places;
    for (int i = 0; i <= kSteps; ++i) {
      const gp_Pnt p = curve.Value(first + (last - first) * i / kSteps);
      if (i % 3 == 0) {
        places.push_back(point_place(p));
      }
      BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), face);
      const double gap = distance.IsDone() ? distance.Value() : std::numeric_limits<double>::infinity();
      if (gap > worst) {
        worst = gap;
        at = p;
      }
    }
    if (worst > kGuideTolerance) {
      // The farthest point is the last place (painted), not words.
      places.push_back(point_place(at));
      throw std::invalid_argument(placed_error(
          "boundary surface: the surface does not run through a guide curve (a guide must lie inside the loop)",
          "boundary surface: the face runs " + gap_text(worst) + " off " + guide.label + " at its farthest, more than " +
              gap_text(kGuideTolerance) + " (a guide must lie inside the loop)",
          places));
    }
  }
}

// --- Curves that a surface leaves a plane at right angles along
// (mitcad#6981, GitHub #1961)
//
// The half of a symmetric part leaves its mirror plane squarely, or a
// crease shows down the middle. Along a curve in the plane the surface is
// square to it where its tangent plane holds the plane's normal, as the
// strip swept from the curve along that normal has it. The surface and its
// image then have one tangent plane along the curve, and one curvature
// across it: the reflection turns the direction across round and keeps the
// surface's normal, so the normal curvature in that direction is the same
// on both sides.

// Points measured along a curve that is to lie in a plane.
constexpr int kInPlaneSteps = 32;

// " at (x, y, z)" for an error's detail (only inside placed_error(), which
// paints the point for the person).
std::string at_text(const gp_Pnt& p) {
  std::ostringstream out;
  out << " at (" << p.X() << ", " << p.Y() << ", " << p.Z() << ")";
  return out.str();
}

// Refuses a curve that lies more than kFaceTolerance off the plane the
// surface is to leave at right angles along it, the farthest point
// painted; `label` the curve for agents.
void require_in_plane(const Adaptor3d_Curve& curve, const gp_Pln& plane, const std::string& label) {
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  double worst = 0.0;
  gp_Pnt where;
  for (int i = 0; i <= kInPlaneSteps; ++i) {
    const gp_Pnt p = curve.Value(first + (last - first) * i / kInPlaneSteps);
    const double off = plane.Distance(p);
    if (off > worst) {
      worst = off;
      where = p;
    }
  }
  if (worst > kFaceTolerance) {
    throw std::invalid_argument(placed_error(
        "boundary surface: a curve that the surface leaves a plane at right angles along does not lie in the plane",
        "boundary surface: " + label + " lies " + gap_text(worst) + " off the plane, more than " +
            gap_text(kFaceTolerance) + at_text(where),
        {point_place(where)}));
  }
}

// Refuses a surface that does not leave the plane at right angles along a
// curve; `off` how, for agents, at `p`, which is painted.
[[noreturn]] void throw_not_square(const std::string& label, const std::string& off, const gp_Pnt& p) {
  throw std::invalid_argument(placed_error(
      "boundary surface: the surface could not be made to leave a plane at right angles along its curve",
      "boundary surface: along " + label + " " + off + at_text(p), {point_place(p)}));
}

// An edge of a loop the filled face leaves a plane at right angles along.
struct SquareEdge {
  TopoDS_Edge edge;
  gp_Dir normal;
  std::string label;
};

// The strip swept from the edge both ways along `normal`, the support of
// the filling's constraint along the edge, which gets its curve on it.
TopoDS_Face square_strip(const TopoDS_Edge& edge, const gp_Dir& normal) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull()) {
    throw std::runtime_error("boundary surface: an edge has no curve");
  }
  const double half = std::max(1.0, GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge)));
  const occ::handle<Geom_Surface> surface = new Geom_SurfaceOfLinearExtrusion(curve, normal);
  BRepBuilderAPI_MakeFace strip(surface, first, last, -half, half, Precision::Confusion());
  if (!strip.IsDone()) {
    throw std::runtime_error("boundary surface: no strip square to the plane could be made along a curve");
  }
  // The curve is the strip's line v = 0, at the edge's own parameters.
  const occ::handle<Geom2d_Curve> line = new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(1.0, 0.0));
  BRep_Builder().UpdateEdge(edge, line, strip.Face(), BRep_Tool::Tolerance(edge));
  return strip.Face();
}

// Refuses a filled face that is more than kSquareFill radians off square
// to the plane half way along an edge of `square` (a loop that lies in the
// plane itself has no such face; near the loop's corners the neighbouring
// boundaries may lean the face, as beside any tangent boundary).
void check_square_fill(const TopoDS_Face& face, const std::vector<SquareEdge>& square) {
  if (square.empty()) {
    return;
  }
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  ShapeAnalysis_Surface projection(surface);
  for (const SquareEdge& side : square) {
    const BRepAdaptor_Curve curve(side.edge);
    const gp_Pnt p = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    const gp_Pnt2d uv = projection.ValueOfUV(p, Precision::Confusion());
    gp_Pnt on;
    gp_Vec du, dv;
    surface->D1(uv.X(), uv.Y(), on, du, dv);
    const gp_Vec normal = du.Crossed(dv);
    if (normal.Magnitude() < 1.0e-12) {
      throw_not_square(side.label, "the face has no normal", p);
    }
    const double lean = std::asin(std::min(1.0, std::abs(normal.Normalized().Dot(gp_Vec(side.normal)))));
    if (lean > kSquareFill) {
      throw_not_square(side.label, "the face is " + std::to_string(lean) + " rad off square to the plane", p);
    }
  }
}

// --- A loop of the edges of several bodies (mitcad#4146, GitHub #1393)

// The ends of chains of edges of separate bodies (surfaces trimmed and
// swept on their own, not stitched) close the loop where they lie this
// close: Stitch's default tolerance and the import's geometric tolerance
// (mitcad#224).
constexpr double kChainsJoin = 0.01; // mm

// The most the fill's approximation may turn the plate's normal along a
// tangent (G1 or G2) boundary (mitcad#4214): the fill's tangency is checked
// to 0.005 rad, the plate's own accounts for the rest.
constexpr double kKeptTangency = 0.002; // rad

// Refuses a loop whose boundary `from` (0-based) ends at `at` with nothing
// nearer than `near_point` on boundary `to`: in words for a person, both
// places painted, the boundaries (1-based) and the gap for agents.
[[noreturn]] void throw_gap(std::size_t from, const gp_Pnt& at, std::size_t to, const gp_Pnt& near_point) {
  throw std::invalid_argument(placed_error(
      "boundary surface: the loop does not close: there is a gap between two of its boundary edges",
      "boundary surface: the loop does not close: boundary " + std::to_string(from + 1) + " ends " +
          gap_text(at.Distance(near_point)) + " from boundary " + std::to_string(to + 1) + ", more than " +
          gap_text(kChainsJoin),
      {point_place(at), point_place(near_point)}));
}

// An edge of a boundary in the loop's order, and the body's edge it is (or
// is a piece of; -1 for a sketch curve's).
struct LoopEdge {
  TopoDS_Edge edge;
  int index = -1;
};

// The edge's parameter at `fraction` (0 to 1) of its range, counted the
// way the boundary runs along it.
double parameter_at(const TopoDS_Edge& edge, double fraction) {
  double first = 0.0;
  double last = 0.0;
  BRep_Tool::Range(edge, first, last);
  return edge.Orientation() == TopAbs_REVERSED ? last - fraction * (last - first) : first + fraction * (last - first);
}

// A place along a boundary's edges: k + f is the fraction f of its k-th
// edge (0-based) from where the boundary enters it; 0 its start, the
// number of edges its end.
gp_Pnt point_at(const std::vector<LoopEdge>& edges, double place) {
  const std::size_t k = std::min(static_cast<std::size_t>(std::max(place, 0.0)), edges.size() - 1);
  const TopoDS_Edge& edge = edges[k].edge;
  return BRepAdaptor_Curve(edge).Value(parameter_at(edge, std::clamp(place - static_cast<double>(k), 0.0, 1.0)));
}

// The place on the boundary's edges nearest to `p` and its distance. The
// projection onto a line falls back to the whole line when the nearest
// point is an end of the edge (ShapeAnalysis_Curve::ProjectAct), so a point
// on the line past the edge would read 0 away: the parameter is kept to
// the edge (its nearer end) and the distance measured to that point (mitcad#4146:
// two edges in line, the end of another boundary on the second).
std::pair<double, double> nearest_place(const std::vector<LoopEdge>& edges, const gp_Pnt& p) {
  double best = std::numeric_limits<double>::infinity();
  double place = 0.0;
  const ShapeAnalysis_Curve analysis;
  for (std::size_t k = 0; k < edges.size(); ++k) {
    const BRepAdaptor_Curve curve(edges[k].edge);
    gp_Pnt nearest;
    double t = 0.0;
    analysis.Project(curve, p, Precision::Confusion(), nearest, t, false);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    if (curve.IsPeriodic()) {
      t = ElCLib::InPeriod(t, first, first + curve.Period());
    }
    const double low = std::min(first, last);
    const double high = std::max(first, last);
    if (t < low || t > high) {
      // Off the edge: its nearer end.
      t = p.Distance(curve.Value(low)) <= p.Distance(curve.Value(high)) ? low : high;
    }
    const double d = p.Distance(curve.Value(t));
    if (d < best) {
      const double along = last > first ? (t - first) / (last - first) : 0.0;
      best = d;
      place = static_cast<double>(k) +
              std::clamp(edges[k].edge.Orientation() == TopAbs_REVERSED ? 1.0 - along : along, 0.0, 1.0);
    }
  }
  return {best, place};
}

// The piece of the edge between the fractions `from` and `to` of it (the
// way the boundary runs along it, from < to), with the edge's curves (on
// its faces too) and orientation; the edge's own vertex at an end that is
// the edge's, a new one at a cut.
TopoDS_Edge edge_piece(const TopoDS_Edge& edge, double from, double to) {
  double first = 0.0;
  double last = 0.0;
  BRep_Tool::Range(edge, first, last);
  double a = parameter_at(edge, from);
  double b = parameter_at(edge, to);
  if (a > b) {
    std::swap(a, b);
  }
  // In the edge's own coordinates, without its location and orientation.
  TopoDS_Edge bare = TopoDS::Edge(edge.Oriented(TopAbs_FORWARD));
  bare.Location(TopLoc_Location());
  TopoDS_Vertex start;
  TopoDS_Vertex end;
  TopExp::Vertices(bare, start, end);
  const BRepAdaptor_Curve curve(bare);
  BRep_Builder builder;
  const double tolerance = BRep_Tool::Tolerance(edge);
  const auto vertex_at = [&](double t, const TopoDS_Vertex& own, double own_t) {
    if (!own.IsNull() && std::abs(t - own_t) <= Precision::PConfusion()) {
      return own;
    }
    TopoDS_Vertex made;
    builder.MakeVertex(made, curve.Value(t), tolerance);
    return made;
  };
  TopoDS_Edge piece = TopoDS::Edge(bare.EmptyCopied());
  builder.Add(piece, vertex_at(a, start, first).Oriented(TopAbs_FORWARD));
  builder.Add(piece, vertex_at(b, end, last).Oriented(TopAbs_REVERSED));
  builder.Range(piece, a, b);
  piece.Location(edge.Location());
  piece.Orientation(edge.Orientation());
  return piece;
}

// A loop with two chains of edges or more whose chains end on others
// rather than at their ends (mitcad#4146, GitHub #1393: separate surfaces
// round a hole lie edge on edge, so the hole's side is a part of a longer
// edge that runs on along a neighbour; Stitch splits such edges where the
// others meet them, the loop has to too). As a loop of sketch curves
// (curve_loop.rs, mitcad#3212): an end of a boundary that lies on another
// boundary within kChainsJoin, not at its end, cuts that boundary there,
// and each boundary keeps its part between its two joins (its ends that
// meet other ends or lie on others, and the places others end on it); the
// parts beyond, which lead away from the loop, are left out. A boundary
// with fewer joins ends with nothing near: a gap, refused in words; one
// with more could close the loop more than one way, refused too. Nothing
// changes where no boundary ends on another (join_chains_of_bodies then
// checks the ends); a closed boundary leaves the loop to the filling.
// `wires` and `edges` are each boundary's, made again for a part.
void cut_at_joins(std::vector<TopoDS_Wire>& wires, std::vector<std::vector<LoopEdge>>& edges) {
  struct End {
    std::size_t boundary;
    double place;
    gp_Pnt point;
  };
  std::vector<End> ends;
  for (std::size_t i = 0; i < edges.size(); ++i) {
    if (edges[i].empty()) {
      continue;
    }
    if (!wires[i].IsNull() && BRep_Tool::IsClosed(wires[i])) {
      return;
    }
    const double count = static_cast<double>(edges[i].size());
    ends.push_back({i, 0.0, point_at(edges[i], 0.0)});
    ends.push_back({i, count, point_at(edges[i], count)});
  }
  std::vector<std::vector<double>> joins(edges.size());
  bool cut = false;
  for (const End& end : ends) {
    const bool joined = std::any_of(ends.begin(), ends.end(), [&](const End& other) {
      return other.boundary != end.boundary && other.point.Distance(end.point) <= kChainsJoin;
    });
    if (joined) {
      joins[end.boundary].push_back(end.place);
      continue;
    }
    // On another boundary, which it cuts there.
    double best = std::numeric_limits<double>::infinity();
    std::size_t on = edges.size();
    double at = 0.0;
    for (std::size_t j = 0; j < edges.size(); ++j) {
      if (j == end.boundary || edges[j].empty()) {
        continue;
      }
      const auto [d, place] = nearest_place(edges[j], end.point);
      if (d < best) {
        best = d;
        on = j;
        at = place;
      }
    }
    if (on < edges.size() && best <= kChainsJoin) {
      joins[end.boundary].push_back(end.place);
      joins[on].push_back(at);
      cut = true;
    }
  }
  if (!cut) {
    return;
  }
  for (std::size_t i = 0; i < edges.size(); ++i) {
    if (edges[i].empty()) {
      continue;
    }
    std::vector<double>& places = joins[i];
    std::sort(places.begin(), places.end());
    places.erase(std::unique(places.begin(), places.end(), [](double a, double b) { return b - a <= 1.0e-9; }),
                 places.end());
    const double count = static_cast<double>(edges[i].size());
    if (places.size() < 2) {
      // An end that meets nothing: the nearest place of another boundary.
      const double free_place = !places.empty() && places.front() <= 1.0e-9 ? count : 0.0;
      const gp_Pnt free_point = point_at(edges[i], free_place);
      double best = std::numeric_limits<double>::infinity();
      std::size_t to = i;
      gp_Pnt near_point = free_point;
      for (std::size_t j = 0; j < edges.size(); ++j) {
        if (j == i || edges[j].empty()) {
          continue;
        }
        const auto [d, place] = nearest_place(edges[j], free_point);
        if (d < best) {
          best = d;
          to = j;
          near_point = point_at(edges[j], place);
        }
      }
      throw_gap(i, free_point, to, near_point);
    }
    if (places.size() > 2) {
      std::vector<ErrorPlace> painted;
      for (const double place : places) {
        painted.push_back(point_place(point_at(edges[i], place)));
      }
      throw std::invalid_argument(placed_error(
          "boundary surface: the loop could close more than one way: more than two boundary edges meet one of them",
          "boundary surface: boundary " + std::to_string(i + 1) + " is met at " + std::to_string(places.size()) +
              " places; a loop meets each boundary at two",
          painted));
    }
    const double from = places[0];
    const double to = places[1];
    if (from <= 1.0e-9 && to >= count - 1.0e-9) {
      continue; // the whole boundary
    }
    std::vector<LoopEdge> kept;
    BRep_Builder builder;
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    for (std::size_t k = 0; k < edges[i].size(); ++k) {
      const double low = std::max(from - static_cast<double>(k), 0.0);
      const double high = std::min(to - static_cast<double>(k), 1.0);
      if (high - low <= 1.0e-9) {
        continue;
      }
      const LoopEdge& edge = edges[i][k];
      const TopoDS_Edge piece = low <= 1.0e-9 && high >= 1.0 - 1.0e-9 ? edge.edge : edge_piece(edge.edge, low, high);
      kept.push_back({piece, edge.index});
      builder.Add(wire, piece);
    }
    edges[i] = kept;
    wires[i] = wire;
  }
}

// A loop with two chains of edges or more, each the edges of a working
// copy of its body: the filling joins two chains only where their ends lie
// within both end vertices' tolerances, and the copies of two bodies share
// no vertex. Each end of a chain (or of a chain of sketch curves among
// them) is joined to the nearest end of another chain within kChainsJoin,
// the two vertices' tolerances raised to their distance, so that the loop
// closes and the face's edges share their corners; an end that has none
// that near is a gap, refused in words with both ends painted (agents read
// the boundaries, 1-based in the loop's order, and the gap). `wires` holds
// each boundary's wire; a closed one leaves the loop to the filling.
void join_chains_of_bodies(const std::vector<TopoDS_Wire>& wires) {
  struct End {
    std::size_t wire;
    TopoDS_Vertex vertex;
    gp_Pnt point;
  };
  std::vector<End> ends;
  for (std::size_t i = 0; i < wires.size(); ++i) {
    if (wires[i].IsNull()) {
      continue;
    }
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(wires[i], first, last);
    if (first.IsNull() || last.IsNull() || first.IsSame(last) || BRep_Tool::IsClosed(wires[i])) {
      return;
    }
    ends.push_back({i, first, BRep_Tool::Pnt(first)});
    ends.push_back({i, last, BRep_Tool::Pnt(last)});
  }
  BRep_Builder builder;
  for (const End& end : ends) {
    const End* nearest = nullptr;
    double best = std::numeric_limits<double>::infinity();
    for (const End& other : ends) {
      const double d = end.point.Distance(other.point);
      if (other.wire != end.wire && d < best) {
        best = d;
        nearest = &other;
      }
    }
    if (nearest == nullptr) {
      return;
    }
    if (best > kChainsJoin) {
      throw_gap(end.wire, end.point, nearest->wire, nearest->point);
    }
    const double tolerance = best + Precision::Confusion();
    for (const TopoDS_Vertex& vertex : {end.vertex, nearest->vertex}) {
      if (BRep_Tool::Tolerance(vertex) < tolerance) {
        builder.UpdateVertex(vertex, tolerance);
      }
    }
  }
}

// A loop of two chains or more (of sketch curves, curve features' curves
// or edges of bodies; mitcad#4714): each chain's edges share their inner
// corners, but two chains only meet within their end vertices' tolerances
// (join_within_model_tolerance, join_chains_of_bodies). The filling joins
// such ends by making the edge again with the wire's vertex, and it keeps
// the made edge for the face only when the edge joins the wire there
// alone: an edge that joins its own chain by a shared vertex and the
// loop's start by nearness (the last edge of a closing chain of two edges
// or more) is made again with the shared corner but the face is built from
// the edge as it was, its corner a vertex of its own, and the face's wire
// does not close ("the filled face is not valid"). So the loop's edges are
// joined here first, in the loop's order, each edge that meets another
// chain's end made again with that end's vertex (its curves, and an edge
// of a body's curves on its faces, kept), so that the filling is given
// edges that share every corner. `edges` holds each boundary's edges in
// order; when they do not join one after another (not a loop's order) they
// stay as they were.
void share_corners(std::vector<std::vector<LoopEdge>>& edges) {
  std::size_t boundaries = 0;
  for (const std::vector<LoopEdge>& boundary : edges) {
    if (!boundary.empty()) {
      ++boundaries;
    }
  }
  if (boundaries < 2) {
    return;
  }
  BRepBuilderAPI_MakeWire joined;
  std::vector<std::vector<LoopEdge>> shared = edges;
  for (std::vector<LoopEdge>& boundary : shared) {
    for (LoopEdge& edge : boundary) {
      joined.Add(edge.edge);
      if (!joined.IsDone()) {
        return;
      }
      edge.edge = TopoDS::Edge(joined.Edge().Oriented(edge.edge.Orientation()));
    }
  }
  edges = shared;
}

ShapePtr fill(const std::string& feature, const std::vector<BoundaryCurve>& loop,
              const std::vector<BoundaryCurve>& guides) {
  BRepOffsetAPI_MakeFilling filling(3, 15, 2, false, 1.0e-5, 1.0e-4, 1.0e-2, 0.1, 8, 9);
  // The plate is approximated by at most 9 patches of degree 8, checked for
  // distance only; near a sharp turn of a tangent boundary (two tangent
  // chains meeting in line and bending opposite ways, mitcad#4214) that
  // turned the plate's normal by up to 0.05 rad within a patch of the joint.
  // Port patch 4214: where the approximation turns it by more than
  // kKeptTangency along a G1 or G2 boundary, it is made again with patches
  // cut there; a fill that keeps its tangency is approximated as before.
  filling.SetApproxG1Tolerance(kKeptTangency);
  std::vector<Chain> chains; // their copies stay while the filling runs
  chains.reserve(loop.size());
  // The chains of sketch curves' wires, null for the other boundaries.
  std::vector<TopoDS_Wire> wires(loop.size());
  for (std::size_t i = 0; i < loop.size(); ++i) {
    if (loop[i].kind == BoundaryCurve::Kind::Curves) {
      wires[i] = detail::path_wire(loop[i].curves);
    }
  }
  join_within_model_tolerance(wires);
  // The chains of edges, each of a working copy of its body (`chain_at`:
  // the boundary's chain); with two or more (of several bodies, mitcad#4146)
  // their ends are joined, a gap refused.
  std::vector<std::size_t> chain_at(loop.size(), 0);
  std::vector<TopoDS_Wire> all_wires = wires;
  // Each boundary's edges in order, a chain's with the body's edge each is
  // (or is a piece of).
  std::vector<std::vector<LoopEdge>> loop_edges(loop.size());
  for (std::size_t i = 0; i < loop.size(); ++i) {
    if (loop[i].kind == BoundaryCurve::Kind::Edges) {
      chains.push_back(chain_of(loop[i].edges, loop[i].continuity != Continuity::G0, "boundary surface"));
      chain_at[i] = chains.size() - 1;
      all_wires[i] = chains.back().wire;
      for (const TopoDS_Edge& edge : wire_edges(chains.back().wire)) {
        loop_edges[i].push_back({edge, chains.back().body->edge_index(edge)});
      }
    } else if (loop[i].kind == BoundaryCurve::Kind::Curves) {
      for (const TopoDS_Edge& edge : wire_edges(wires[i])) {
        loop_edges[i].push_back({edge, -1});
      }
    }
  }
  if (chains.size() > 1) {
    cut_at_joins(all_wires, loop_edges);
    join_chains_of_bodies(all_wires);
  }
  share_corners(loop_edges);
  // The edges the face leaves a plane at right angles along (mitcad#6981).
  std::vector<SquareEdge> square;
  for (std::size_t i = 0; i < loop.size(); ++i) {
    const BoundaryCurve& curve = loop[i];
    switch (curve.kind) {
    case BoundaryCurve::Kind::Point:
      throw std::invalid_argument("boundary surface: a boundary loop is made of curves, not points");
    case BoundaryCurve::Kind::Curves: {
      if (curve.normal_to && curve.continuity != Continuity::G0) {
        // Square to the plane (mitcad#6981): tangent to the strip along its
        // normal, for G2 too (the strip is straight across, which a face
        // curved alike on both sides of the plane need not be).
        const gp_Dir normal = curve.normal_to->Axis().Direction();
        const std::string label = "boundary " + std::to_string(i + 1);
        for (const LoopEdge& edge : loop_edges[i]) {
          require_in_plane(BRepAdaptor_Curve(edge.edge), *curve.normal_to, label);
          filling.Add(edge.edge, square_strip(edge.edge, normal), GeomAbs_G1, true);
          square.push_back({edge.edge, normal, label});
        }
        break;
      }
      const TopoDS_Face support = plane_face(curve.plane, all_wires[i]);
      for (const LoopEdge& edge : loop_edges[i]) {
        if (curve.continuity == Continuity::G0) {
          filling.Add(edge.edge, GeomAbs_C0, true);
        } else {
          filling.Add(edge.edge, support, order_of(curve.continuity), true);
        }
      }
      break;
    }
    case BoundaryCurve::Kind::Edges: {
      const Chain& chain = chains.at(chain_at[i]);
      for (const LoopEdge& edge : loop_edges[i]) {
        if (curve.continuity == Continuity::G0) {
          filling.Add(edge.edge, GeomAbs_C0, true);
        } else {
          // A piece of an edge keeps the edge's curves on its faces.
          filling.Add(edge.edge, chain.body->face(chain.face_of.at(edge.index)), order_of(curve.continuity), true);
        }
      }
      break;
    }
    }
  }
  // The guides (mitcad#2526): curves the plate runs through, not bounds,
  // so the face's edges stay the loop's and no guide splits it.
  const std::vector<GuideEdge> guided = guide_edges(guides);
  for (const GuideEdge& guide : guided) {
    filling.Add(guide.edge, GeomAbs_C0, false);
  }
  detail::build(filling);
  if (!filling.IsDone()) {
    throw std::runtime_error(guided.empty() ? "boundary surface: the loop could not be filled"
                                            : "boundary surface: the loop could not be filled through its guide "
                                              "curves");
  }
  const TopoDS_Face face = TopoDS::Face(filling.Shape());
  double loop_gap = 0.0;
  // Filling sets its first tolerance from the plate constraint error
  // before the plate is approximated by the final B-spline surface. On
  // that surface an edge's pcurve can be farther from its 3D curve.
  // Check the resulting curves over their shared parameter range, keeping
  // the original 3D boundary and updating only the filling's new edges.
  BRep_Builder builder;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    if (!BRep_Tool::SameParameter(edge) || !BRep_Tool::SameRange(edge)) {
      BRepLib::SameParameter(edge, Precision::Confusion(), true);
    }
    if (!BRep_Tool::SameParameter(edge) || !BRep_Tool::SameRange(edge)) {
      throw std::runtime_error("boundary surface: the filled face's edge could not be matched to the surface");
    }
    const auto gap = detail::curve_on_surface_gap(edge, face);
    if (!gap) {
      throw std::runtime_error("boundary surface: the distance from an edge to the filled face could not be checked");
    }
    loop_gap = std::max(loop_gap, *gap);
    if (*gap > BRep_Tool::Tolerance(edge)) {
      // Allow for one modelling precision unit when the check is repeated.
      builder.UpdateEdge(edge, *gap + Precision::Confusion());
    }
  }
  BRepLib::UpdateTolerances(face);
  if (!BRepCheck_Analyzer(face, true, false, true).IsValid()) {
    throw std::runtime_error("boundary surface: the filled face is not valid");
  }
  if (!guided.empty()) {
    check_guided(face, guided, loop_gap);
  }
  check_square_fill(face, square);
  return one_face(feature, "boundary", face);
}

// The edge's curve as a B-spline, running as its wire runs it.
occ::handle<Geom_BSplineCurve> edge_spline(const TopoDS_Edge& edge) {
  TopLoc_Location location;
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
  if (curve.IsNull()) {
    throw std::runtime_error("boundary surface: an edge has no curve");
  }
  occ::handle<Geom_Curve> placed = occ::down_cast<Geom_Curve>(curve->Transformed(location.Transformation()));
  occ::handle<Geom_BSplineCurve> piece = GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(placed, first, last));
  if (edge.Orientation() == TopAbs_REVERSED) {
    piece->Reverse();
  }
  return piece;
}

// One B-spline curve along a wire's edges in order. Each run of edges that
// meet tangentially (a line, an arc, a line) is one curve by arc length,
// continuous in its first derivative across the joins
// (detail::joined_tangent_edges, as Loft's Merge joins a run; a closed
// wire tangent all round is one smooth ring), mitcad#5969: joined at each
// edge's own parameter speed (a line's length, an arc's angle), the curve
// was tangent at the joins but only C0 in its parameter, the network's
// surface and the one-way loft's too, and the kernel's offset refuses a C0
// face (Offset Surface, Thicken and Shell of the face failed at once).
// Runs that meet at a corner, and single edges, are joined end to end as
// they are: C0 there is the curves' own corner.
// `by_length`: a single edge whose spline is rational (an arc, an ellipse)
// is one by arc length too, a polynomial one continuous in its second
// derivative (detail::joined_tangent_edges, within 1e-8 mm), mitcad#6981:
// the spline of an arc of 150 degrees or more has a knot where its second
// derivative and its weights' first one jump, so the surface through it is
// not smooth there, and detail::polynomial_surface, which asks for C2, left
// it by 0.05 mm. network_curves() says when.
occ::handle<Geom_BSplineCurve> curve_of(const TopoDS_Wire& wire, bool by_length) {
  std::vector<TopoDS_Edge> edges;
  for (const TopoDS_Edge& edge : wire_edges(wire)) {
    if (!BRep_Tool::Degenerated(edge)) {
      edges.push_back(edge);
    }
  }
  if (edges.empty()) {
    throw std::invalid_argument("boundary surface: a boundary has no curves");
  }
  std::vector<std::vector<TopoDS_Edge>> runs;
  for (const TopoDS_Edge& edge : edges) {
    if (!runs.empty() && detail::runs_on_smoothly(runs.back().back(), edge)) {
      runs.back().push_back(edge);
    } else {
      runs.push_back({edge});
    }
  }
  const bool ring = edges.size() > 1 && runs.size() == 1 && BRep_Tool::IsClosed(wire) &&
                    detail::runs_on_smoothly(edges.back(), edges.front());
  GeomConvert_CompCurveToBSplineCurve joined;
  for (const std::vector<TopoDS_Edge>& run : runs) {
    occ::handle<Geom_BSplineCurve> piece;
    if (run.size() == 1) {
      piece = edge_spline(run.front());
    }
    if (piece.IsNull() || (by_length && piece->IsRational())) {
      try {
        piece = detail::joined_tangent_edges(run, ring, "the tangent curves of a boundary");
      } catch (const std::runtime_error& e) {
        throw std::runtime_error(std::string("boundary surface: ") + e.what());
      }
    }
    if (!joined.Add(piece, 1.0e-5, true)) {
      throw std::invalid_argument("boundary surface: the curves of a boundary do not join end to end");
    }
  }
  return joined.BSplineCurve();
}

// A boundary's wire (sketch curves or a body's edges); `keep` holds the
// copy the edges are of.
TopoDS_Wire boundary_wire(const BoundaryCurve& curve, std::vector<Chain>& keep) {
  if (curve.kind == BoundaryCurve::Kind::Curves) {
    return detail::path_wire(curve.curves);
  }
  keep.push_back(chain_of(curve.edges, false, "boundary surface"));
  return keep.back().wire;
}

// The curves of a network as B-splines, in the order given: the ways'
// (null for a point) and the crossing curves'.
struct NetworkCurves {
  std::vector<occ::handle<Geom_BSplineCurve>> ways;
  std::vector<occ::handle<Geom_BSplineCurve>> across;
};

// Whether the surface through the curves would have weights and a knot
// where its second derivative may jump, which the approximation of
// detail::polynomial_surface, smooth there, misses: one of the curves is
// rational, and one (the same or another) is not C2.
bool rational_and_uneven(const NetworkCurves& curves) {
  bool rational = false;
  bool uneven = false;
  for (const auto* way : {&curves.ways, &curves.across}) {
    for (const occ::handle<Geom_BSplineCurve>& curve : *way) {
      if (!curve.IsNull()) {
        rational = rational || curve->IsRational();
        uneven = uneven || curve->Continuity() < GeomAbs_C2;
      }
    }
  }
  return rational && uneven;
}

// The network's curves. Where an outer curve leaves a plane at right angles
// (`square`, mitcad#6981) every arc and ellipse runs by its length, a
// polynomial (curve_of), so that the corrections add to the surface as it
// is. Where one meets a face (`meeting`) they do so only when the surface
// could not be made polynomial otherwise (mitcad#7052: an arc of 150
// degrees or more, a corner or a joined chain beside an arc): other
// networks keep the curves' own parameters, and so the surface between the
// curves that saved designs have.
NetworkCurves network_curves(const std::vector<BoundaryCurve>& u, const std::vector<BoundaryCurve>& v, bool square,
                             bool meeting, std::vector<Chain>& keep) {
  const auto wires = [&keep](const std::vector<BoundaryCurve>& curves) {
    std::vector<TopoDS_Wire> made;
    for (const BoundaryCurve& curve : curves) {
      made.push_back(curve.kind == BoundaryCurve::Kind::Point ? TopoDS_Wire() : boundary_wire(curve, keep));
    }
    return made;
  };
  const auto splines = [](const std::vector<TopoDS_Wire>& of, bool by_length) {
    std::vector<occ::handle<Geom_BSplineCurve>> made;
    for (const TopoDS_Wire& wire : of) {
      made.push_back(wire.IsNull() ? occ::handle<Geom_BSplineCurve>() : curve_of(wire, by_length));
    }
    return made;
  };
  const std::vector<TopoDS_Wire> ways = wires(u);
  const std::vector<TopoDS_Wire> across = wires(v);
  NetworkCurves curves{splines(ways, square), splines(across, square)};
  if (meeting && !square && rational_and_uneven(curves)) {
    curves = NetworkCurves{splines(ways, true), splines(across, true)};
  }
  return curves;
}

// --- A network's crossings (mitcad#2333)
//
// GeomFill_Gordon builds the surface over each curve's whole range: it
// snaps contacts near the curves' ends but does not cut back a curve that
// runs on past the outer crossing curves (it takes crossings away from the
// ends only for a closed seam), so such a network failed. Each open curve
// is cut back to its first and last crossing first; a pair that does not
// meet is reported by name.

// The tolerance the curves of a network cross within (Gordon's too).
constexpr double kNetwork = 1.0e-3;
// Contacts of one pair closer together than this are one crossing.
constexpr double kOneCrossing = 1.0e-2;

// A place where two curves come near: the parameters on each and the points
// there.
struct Contact {
  double a = 0.0;
  double b = 0.0;
  gp_Pnt pa;
  gp_Pnt pb;

  double gap() const { return pa.Distance(pb); }
};

// Where two curves meet: their crossings (each once) within kNetwork, and
// their nearest points whether they meet or not.
struct Meeting {
  std::vector<Contact> crossings;
  Contact nearest;
  bool near_known = false;
};

void consider(Meeting& meeting, const Contact& contact) {
  if (!meeting.near_known || contact.gap() < meeting.nearest.gap()) {
    meeting.nearest = contact;
    meeting.near_known = true;
  }
  if (contact.gap() > kNetwork) {
    return;
  }
  for (Contact& known : meeting.crossings) {
    if (known.pa.Distance(contact.pa) <= kOneCrossing) {
      if (contact.gap() < known.gap()) {
        known = contact;
      }
      return;
    }
  }
  meeting.crossings.push_back(contact);
}

// The places where the curves `a` and `b` come near: their extrema, their
// nearest points (also at their ends), each end on the other curve and the
// ends together, as GeomFill_Gordon looks for its contacts.
Meeting meeting_of(const occ::handle<Geom_BSplineCurve>& a, const occ::handle<Geom_BSplineCurve>& b) {
  Meeting meeting;
  const auto add = [&](double ua, double ub) {
    Contact contact;
    contact.a = ua;
    contact.b = ub;
    contact.pa = a->Value(ua);
    contact.pb = b->Value(ub);
    consider(meeting, contact);
  };
  try {
    GeomAPI_ExtremaCurveCurve extrema(a, b);
    if (!extrema.IsParallel()) {
      for (int i = 1; i <= extrema.NbExtrema(); ++i) {
        double ua = 0.0;
        double ub = 0.0;
        extrema.Parameters(i, ua, ub);
        add(ua, ub);
      }
    }
    double ua = 0.0;
    double ub = 0.0;
    if (extrema.TotalLowerDistanceParameters(ua, ub)) {
      add(ua, ub);
    }
  } catch (const Standard_Failure&) {
    // (Curves that run side by side: their ends below say where they meet.)
  }
  const std::array<double, 2> ends_a{a->FirstParameter(), a->LastParameter()};
  const std::array<double, 2> ends_b{b->FirstParameter(), b->LastParameter()};
  for (const double ua : ends_a) {
    const GeomAPI_ProjectPointOnCurve on(a->Value(ua), b);
    if (on.NbPoints() > 0) {
      add(ua, on.LowerDistanceParameter());
    }
    for (const double ub : ends_b) {
      add(ua, ub);
    }
  }
  for (const double ub : ends_b) {
    const GeomAPI_ProjectPointOnCurve on(b->Value(ub), a);
    if (on.NbPoints() > 0) {
      add(on.LowerDistanceParameter(), ub);
    }
  }
  return meeting;
}

// A curve of a network as agents read it: "curve one way 2 (c5)",
// "crossing curve 1 (E{…})" (1-based, in the order given; the model adds
// the sketches).
std::string network_label(bool one_way, std::size_t index, const BoundaryCurve& curve) {
  std::string names;
  const auto add = [&names](const std::string& name) {
    if (!name.empty()) {
      names += (names.empty() ? "" : ", ") + name;
    }
  };
  if (curve.kind == BoundaryCurve::Kind::Curves) {
    for (const PathCurve& piece : curve.curves) {
      add(piece.name);
    }
  } else if (curve.kind == BoundaryCurve::Kind::Edges) {
    for (const std::string& edge : curve.edges.edges) {
      add(edge);
    }
    if (names.empty()) {
      names = "free edges";
    }
  }
  const std::string text = std::string(one_way ? "curve one way " : "crossing curve ") + std::to_string(index + 1);
  return names.empty() ? text : text + " (" + names + ")";
}

// A length in an error's detail for agents: "0.4998 mm".
std::string mm_text(double value) {
  std::ostringstream out;
  out << std::setprecision(4) << value << " mm";
  return out.str();
}

// The detail for agents of a pair of a network's curves that does not
// meet (the person reads only that a pair does not meet; the points are
// painted, placed_error() in network_surface): its gap and its nearest
// points.
std::string miss_text(const std::string& pair, const Contact& closest) {
  char text[256];
  std::snprintf(text, sizeof text, " do not meet: %s apart at their nearest, (%g, %g, %g) and (%g, %g, %g)",
                mm_text(closest.gap()).c_str(), closest.pa.X(), closest.pa.Y(), closest.pa.Z(), closest.pb.X(),
                closest.pb.Y(), closest.pb.Z());
  return pair + text;
}

std::string joined(const std::vector<std::string>& items, const char* between) {
  std::string text;
  for (const std::string& item : items) {
    text += (text.empty() ? "" : between) + item;
  }
  return text;
}

// Points along the curve, its ends among them: the curve painted.
void add_along(std::vector<ErrorPlace>& places, const occ::handle<Geom_BSplineCurve>& curve) {
  constexpr int kSteps = 8;
  const double first = curve->FirstParameter();
  const double last = curve->LastParameter();
  for (int i = 0; i <= kSteps; ++i) {
    places.push_back(point_place(curve->Value(first + (last - first) * i / kSteps)));
  }
}

// The curve from its first to its last crossing (`at`: its parameters
// there), an end kept where the crossing lies within kNetwork of it. A
// closed curve stays whole: GeomFill_Gordon opens a closed seam itself.
// Null when the crossings are one point.
occ::handle<Geom_BSplineCurve> between_crossings(const occ::handle<Geom_BSplineCurve>& curve,
                                                 const std::vector<double>& at) {
  const double first = curve->FirstParameter();
  const double last = curve->LastParameter();
  const gp_Pnt start = curve->Value(first);
  const gp_Pnt end = curve->Value(last);
  if (at.empty() || start.Distance(end) <= kNetwork) {
    return curve;
  }
  double from = *std::min_element(at.begin(), at.end());
  double to = *std::max_element(at.begin(), at.end());
  if (curve->Value(from).Distance(start) <= kNetwork) {
    from = first;
  }
  if (curve->Value(to).Distance(end) <= kNetwork) {
    to = last;
  }
  if (!(to - from > Precision::PConfusion()) || curve->Value(from).Distance(curve->Value(to)) <= kNetwork) {
    return {};
  }
  if (from <= first && to >= last) {
    return curve;
  }
  occ::handle<Geom_BSplineCurve> part = occ::down_cast<Geom_BSplineCurve>(curve->Copy());
  part->Segment(std::max(from, first), std::min(to, last));
  return part;
}

// GeomFill_Gordon's result and stage in words, for agents.
const char* gordon_status(GeomFill_Gordon::ResultStatus status) {
  static const char* const names[] = {"not started",
                                      "done",
                                      "invalid input",
                                      "conversion failed",
                                      "intersection failed",
                                      "ordering failed",
                                      "reparametrization failed",
                                      "compatibility failed",
                                      "curve compatibility failed",
                                      "rational reparametrization failed",
                                      "skinning failed",
                                      "reference surface failed",
                                      "knot alignment failed",
                                      "rational degree overflow",
                                      "rational construction failed",
                                      "periodicity failed",
                                      "approximation failed",
                                      "construction failed"};
  const auto i = static_cast<std::size_t>(status);
  return i < sizeof names / sizeof names[0] ? names[i] : "failed";
}

const char* gordon_stage(GeomFill_Gordon::BuildStage stage) {
  static const char* const names[] = {"not started",       "input conversion",   "contact discovery",
                                      "network ordering",  "reparametrization",  "exact construction",
                                      "validation",        "approximation"};
  const auto i = static_cast<std::size_t>(stage);
  return i < sizeof names / sizeof names[0] ? names[i] : "unknown";
}

// The surface through the curves one way and the crossing curves (each a
// B-spline, `u` and `v` the boundaries they are of, for the messages):
// each curve cut back to its first and last crossing, then
// GeomFill_Gordon. Refused in words: a curve one way that does not meet a
// crossing curve (the pairs, their gaps and nearest points in the detail,
// both curves painted), or curves that cross but no surface runs through
// (Gordon's report in the detail, the crossings painted).
// `parts` gets the curves as cut, the ways' first, then the crossing
// curves' (mitcad#4571: the surface runs through them).
occ::handle<Geom_BSplineSurface> network_surface(const std::vector<BoundaryCurve>& u,
                                                 const std::vector<BoundaryCurve>& v,
                                                 const std::vector<occ::handle<Geom_BSplineCurve>>& ways,
                                                 const std::vector<occ::handle<Geom_BSplineCurve>>& across,
                                                 std::vector<occ::handle<Geom_BSplineCurve>>& parts) {
  const char* const every = " (every curve one way must cross every curve the other way)";
  std::vector<std::vector<double>> at_way(ways.size());
  std::vector<std::vector<double>> at_across(across.size());
  std::vector<std::string> misses;
  std::vector<std::string> repeats;
  std::vector<ErrorPlace> missed;
  std::vector<ErrorPlace> crossings;
  std::vector<bool> painted_way(ways.size(), false);
  std::vector<bool> painted_across(across.size(), false);
  for (std::size_t i = 0; i < ways.size(); ++i) {
    for (std::size_t j = 0; j < across.size(); ++j) {
      const Meeting meeting = meeting_of(ways[i], across[j]);
      const std::string pair = network_label(true, i, u[i]) + " and " + network_label(false, j, v[j]);
      if (meeting.crossings.empty()) {
        if (meeting.near_known) {
          misses.push_back(miss_text(pair, meeting.nearest));
          missed.push_back(point_place(meeting.nearest.pa));
          missed.push_back(point_place(meeting.nearest.pb));
        } else {
          misses.push_back(pair + " do not meet");
        }
        if (!painted_way[i]) {
          add_along(missed, ways[i]);
          painted_way[i] = true;
        }
        if (!painted_across[j]) {
          add_along(missed, across[j]);
          painted_across[j] = true;
        }
        continue;
      }
      if (meeting.crossings.size() > 1) {
        repeats.push_back(pair + " cross " + std::to_string(meeting.crossings.size()) + " times");
      }
      for (const Contact& crossing : meeting.crossings) {
        at_way[i].push_back(crossing.a);
        at_across[j].push_back(crossing.b);
        crossings.push_back(point_place(crossing.pa));
      }
    }
  }
  if (!misses.empty()) {
    const std::string said = misses.size() == 1 ? "boundary surface: a curve one way does not meet a crossing curve"
                                                : "boundary surface: curves one way do not meet crossing curves";
    throw std::invalid_argument(placed_error(said + every, "boundary surface: " + joined(misses, "; ") + every, missed));
  }
  const auto cannot = [&](const std::string& why) {
    std::string detail = "boundary surface: no surface runs through the network: " + why;
    if (!repeats.empty()) {
      detail += "; " + joined(repeats, "; ");
    }
    return std::invalid_argument(
        placed_error("boundary surface: the curves cross, but no surface runs through them", detail, crossings));
  };
  NCollection_Array1<occ::handle<Geom_Curve>> profiles(1, static_cast<int>(ways.size()));
  NCollection_Array1<occ::handle<Geom_Curve>> guides(1, static_cast<int>(across.size()));
  for (std::size_t i = 0; i < ways.size(); ++i) {
    const occ::handle<Geom_BSplineCurve> part = between_crossings(ways[i], at_way[i]);
    if (part.IsNull()) {
      throw cannot(network_label(true, i, u[i]) + " crosses the others at one point only");
    }
    profiles(static_cast<int>(i) + 1) = part;
    parts.push_back(part);
  }
  for (std::size_t j = 0; j < across.size(); ++j) {
    const occ::handle<Geom_BSplineCurve> part = between_crossings(across[j], at_across[j]);
    if (part.IsNull()) {
      throw cannot(network_label(false, j, v[j]) + " crosses the others at one point only");
    }
    guides(static_cast<int>(j) + 1) = part;
    parts.push_back(part);
  }
  GeomFill_Gordon gordon;
  gordon.Init(profiles, guides, kNetwork);
  gordon.Perform();
  if (!gordon.IsDone()) {
    const GeomFill_Gordon::BuildReport& report = gordon.Report();
    throw cannot(std::string("the surface fit stopped (") + gordon_status(report.Status) + " at " +
                 gordon_stage(report.FailedStage) + ", contacts up to " + mm_text(report.MaxContactGap) + " apart)");
  }
  // The fit measures how far its surface lies from the curves along them
  // (mitcad#3898): a face that leaves the selected curves is not made.
  const GeomFill_Gordon::BuildReport& report = gordon.Report();
  const double off = std::max(report.MaxProfileDeviation, report.MaxGuideDeviation);
  if (report.IsApproximate || off > kNetwork) {
    throw cannot("the surface fit leaves the curves by up to " + mm_text(off));
  }
  return gordon.Surface();
}

// --- A network meeting faces along its outer curves (mitcad#4571)
//
// The surface through the curves (Gordon's, Coons', or the loft's) is
// corrected along each outer curve that meets a face, side by side: at
// stations along the side, the slope across it loses its part along the
// face's normal (G1), and the bending across it is made the face's normal
// curvature in that direction (G2). The corrections, interpolated along the
// side, are carried across by quintic Hermite bases that are 0, with their
// first two derivatives, at the next curve of the side's way and beyond,
// as an exact B-spline added to the surface: the surface still runs
// through every curve, and is as smooth as it was across the next curve.
// A crossing curve that does not leave the face as the continuity asks
// where it starts would be moved by the correction; that is refused in
// words, as is a side that could not be brought to its face.
//
// An outer curve may leave a plane it lies in at right angles instead
// (mitcad#6981): the slope across keeps only its part along the plane's
// normal (G1), and with G2 the bending across loses its part along it. The
// curvature across is the image's already with G1 (see above); that part
// of the bending is the pace of the lines across the side, which G2 evens
// out so that they and their images join with their second derivative.
// Crossing curves set that pace where they start, so with them it stays.

// Points measured along a curve of the network after the correction.
constexpr int kCheckSteps = 32;
// The bending across a G2 side may differ from the face's by this share of
// the larger curvature (or of 1 / the network's size where both are
// flatter), as Continuity Analysis's default (mitcad#2521).
constexpr double kBendingShare = 0.02;

// The faces an outer curve meets: a chain's faces beside its edges, or the
// face picked for sketch curves (whose bounds the curve must lie within).
struct MetFaces {
  std::vector<TopoDS_Face> faces;
  std::vector<std::string> names; // for the messages
  bool picked = false;
  std::vector<Chain> keep; // the working copy a chain's faces are of
};

MetFaces met_faces(const BoundaryCurve& curve) {
  MetFaces met;
  if (curve.kind == BoundaryCurve::Kind::Edges) {
    met.keep.push_back(chain_of(curve.edges, true, "boundary surface"));
    const Chain& chain = met.keep.back();
    for (const auto& entry : chain.face_of) {
      if (entry.second < 0) {
        continue;
      }
      const TopoDS_Face& face = chain.body->face(entry.second);
      const bool known = std::any_of(met.faces.begin(), met.faces.end(),
                                     [&face](const TopoDS_Face& f) { return f.IsSame(face); });
      if (!known) {
        met.faces.push_back(face);
        const NameList& names = chain.body->face_names(entry.second);
        met.names.push_back(names.empty() ? std::string() : names.front());
      }
    }
    return met;
  }
  if (curve.kind != BoundaryCurve::Kind::Curves || curve.face.empty() || curve.face_body == nullptr) {
    throw std::invalid_argument("boundary surface: a sketch curve or a feature's curve of a network meets a face "
                                "with its continuity: pick the face it meets");
  }
  const std::vector<int> found = detail::resolve_faces(*curve.face_body, {curve.face}, "face");
  if (found.size() != 1) {
    throw std::invalid_argument(face_error(curve.face, "boundary surface: the face a curve meets is not one face",
                                           "boundary surface: face " + curve.face + " is not one face"));
  }
  met.faces.push_back(curve.face_body->face(found.front()));
  met.names.push_back(curve.face);
  met.picked = true;
  return met;
}

// A face's surface at the point nearest `p`: its unit normal and its
// derivatives (for its normal curvature), how far `p` lies from it and
// whether that point is within the face's bounds.
struct FaceFrame {
  gp_Vec normal;
  gp_Vec du, dv, duu, duv, dvv;
  double gap = std::numeric_limits<double>::infinity();
  bool inside = true;
};

FaceFrame frame_on(const TopoDS_Face& face, const gp_Pnt& p, bool bounded) {
  FaceFrame frame;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return frame;
  }
  ShapeAnalysis_Surface analysis(surface);
  gp_Pnt2d uv = analysis.ValueOfUV(p, Precision::Confusion());
  // On a periodic surface the projection may land a period away from the
  // face's own parameters: a point at the seam angle 0 a rounding below it
  // comes back near 2 pi. Bring it into the period centred on the face, so
  // that the classifier sees it where the face is.
  double fu1 = 0.0, fu2 = 0.0, fv1 = 0.0, fv2 = 0.0;
  BRepTools::UVBounds(face, fu1, fu2, fv1, fv2);
  if (surface->IsUPeriodic()) {
    const double half = 0.5 * surface->UPeriod();
    const double mid = 0.5 * (fu1 + fu2);
    uv.SetX(ElCLib::InPeriod(uv.X(), mid - half, mid + half));
  }
  if (surface->IsVPeriodic()) {
    const double half = 0.5 * surface->VPeriod();
    const double mid = 0.5 * (fv1 + fv2);
    uv.SetY(ElCLib::InPeriod(uv.Y(), mid - half, mid + half));
  }
  gp_Pnt at;
  surface->D2(uv.X(), uv.Y(), at, frame.du, frame.dv, frame.duu, frame.dvv, frame.duv);
  const gp_Vec normal = frame.du.Crossed(frame.dv);
  if (normal.Magnitude() < 1.0e-12) {
    return frame; // no normal here: as far as can be
  }
  frame.normal = normal.Normalized();
  frame.gap = analysis.Gap();
  if (bounded) {
    const BRepClass_FaceClassifier classifier(face, uv, kFaceTolerance);
    frame.inside = classifier.State() != TopAbs_OUT;
  }
  return frame;
}

// The face's normal curvature along the tangent `x` times |x|^2: the part
// along the normal of the second derivative of a curve on the face with
// velocity `x`.
double bending(const FaceFrame& frame, const gp_Vec& x) {
  const double e11 = frame.du.Dot(frame.du);
  const double e12 = frame.du.Dot(frame.dv);
  const double e22 = frame.dv.Dot(frame.dv);
  const double det = e11 * e22 - e12 * e12;
  if (std::abs(det) <= 1.0e-18) {
    return 0.0;
  }
  const double r1 = x.Dot(frame.du);
  const double r2 = x.Dot(frame.dv);
  const double a = (r1 * e22 - r2 * e12) / det;
  const double b = (r2 * e11 - r1 * e12) / det;
  return (frame.duu * (a * a) + frame.duv * (2.0 * a * b) + frame.dvv * (b * b)).Dot(frame.normal);
}

// An outer curve of a network that meets faces: the curve as the surface
// runs through it, the next curve of its way (null: a point there), its
// faces, its continuity and its label for the messages.
struct MetSide {
  occ::handle<Geom_BSplineCurve> curve;
  occ::handle<Geom_BSplineCurve> next;
  MetFaces faces;
  Continuity continuity = Continuity::G1;
  std::string label;
  // The plane the curve lies in and the surface leaves at right angles
  // (mitcad#6981), in place of `faces`; `even_pace` whether the bending
  // across loses its part along the plane's normal too.
  std::optional<gp_Pln> plane;
  bool even_pace = false;
};

// The frame of the met face nearest `p` (of a chain's faces, the one the
// point lies on). Refused in words where none runs along the curve there.
FaceFrame met_frame(const MetSide& side, const gp_Pnt& p) {
  FaceFrame best;
  std::size_t which = 0;
  for (std::size_t i = 0; i < side.faces.faces.size(); ++i) {
    FaceFrame frame = frame_on(side.faces.faces[i], p, side.faces.picked);
    if (frame.gap < best.gap) {
      best = frame;
      which = i;
    }
  }
  if (!(best.gap <= kFaceTolerance) || !best.inside) {
    const std::string name = which < side.faces.names.size() ? side.faces.names[which] : std::string();
    const std::string off = std::isfinite(best.gap) ? mm_text(best.gap) : std::string("no normal");
    throw std::invalid_argument(placed_error(
        "boundary surface: the face a curve of the network meets does not run along the curve",
        "boundary surface: face " + name + " does not run along " + side.label + ": " + off +
            (best.inside ? " from it" : " from it, beyond the face's bounds") + at_text(p),
        {point_place(p)}));
  }
  return best;
}

// A side of a surface's parameter rectangle: `fixed` 0 for u = `at` (the
// side runs along v), 1 for v = `at`; `next` the parameter across where
// the next curve of the side's way lies.
struct Side {
  int fixed = 0;
  double at = 0.0;
  double next = 0.0;
};

// The surface's parameter bounds.
struct Bounds {
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
};

Bounds bounds_of(const occ::handle<Geom_BSplineSurface>& surface) {
  Bounds b;
  surface->Bounds(b.u1, b.u2, b.v1, b.v2);
  return b;
}

// The side of the surface the curve runs along (the nearest of the four),
// and where across it the next curve lies (the far side for a point).
Side side_along(const occ::handle<Geom_BSplineSurface>& surface, const MetSide& met) {
  const Bounds b = bounds_of(surface);
  const std::array<double, 4> at{b.u1, b.u2, b.v1, b.v2};
  const std::array<occ::handle<Geom_Curve>, 4> isos{surface->UIso(b.u1), surface->UIso(b.u2), surface->VIso(b.v1),
                                                    surface->VIso(b.v2)};
  const double first = met.curve->FirstParameter();
  const double last = met.curve->LastParameter();
  const ShapeAnalysis_Curve analysis;
  int best = -1;
  double least = 0.0;
  for (int k = 0; k < 4; ++k) {
    double sum = 0.0;
    for (int i = 0; i <= 8; ++i) {
      gp_Pnt on;
      double param = 0.0;
      sum += analysis.Project(isos[static_cast<std::size_t>(k)], met.curve->Value(first + (last - first) * i / 8),
                              Precision::Confusion(), on, param);
    }
    if (best < 0 || sum < least) {
      best = k;
      least = sum;
    }
  }
  Side side;
  side.fixed = best < 2 ? 0 : 1;
  side.at = at[static_cast<std::size_t>(best)];
  // The far side across: where the correction ends with a point there.
  side.next = at[static_cast<std::size_t>(best ^ 1)];
  if (!met.next.IsNull()) {
    const gp_Pnt middle = met.next->Value(0.5 * (met.next->FirstParameter() + met.next->LastParameter()));
    ShapeAnalysis_Surface projection(surface);
    const gp_Pnt2d uv = projection.ValueOfUV(middle, Precision::Confusion());
    side.next = side.fixed == 0 ? uv.X() : uv.Y();
  }
  const double span = side.fixed == 0 ? b.u2 - b.u1 : b.v2 - b.v1;
  // The opposite outer curve (two curves this way) is the far side.
  const double far = at[static_cast<std::size_t>(best ^ 1)];
  if (std::abs(side.next - far) <= 1.0e-6 * span) {
    side.next = far;
  }
  if (!(std::abs(side.next - side.at) > 1.0e-6 * span)) {
    throw std::runtime_error("boundary surface: the next curve of an outer curve that meets a face lies on it");
  }
  return side;
}

// The B-spline coefficients across a side (the side at `at`, the next curve
// at `next`, the surface from `lo` to `hi` across) of the bases that carry
// the corrections: `g1` with slope 1 at the side, `g2` with second
// derivative 1 there, both 0 at it and 0 with their first two derivatives
// at `next` and beyond. They are the quintic Hermite bases h1 and h2 over
// the span (Bezier coefficients (0, 1/5, 2/5, 0, 0, 0) and (0, 0, 1/20, 0,
// 0, 0)), scaled to it; the knot at `next` is triple, so the bases are C2
// there and nothing beyond.
struct Across {
  std::vector<double> knots;
  std::vector<int> mults;
  std::vector<double> g1;
  std::vector<double> g2;
};

Across across_side(const Side& side, double lo, double hi) {
  const double tau = side.next - side.at;
  const bool from_lo = tau > 0.0;
  const std::array<double, 3> c1{0.0, 0.2 * tau, 0.4 * tau};
  const std::array<double, 3> c2{0.0, 0.0, 0.05 * tau * tau};
  const double far = from_lo ? hi : lo;
  const bool whole = side.next == far; // side_along() snaps it there
  Across across;
  // The zeros beyond the side's three coefficients: three of the Bezier
  // span, six more with the triple knot at `next`.
  const std::size_t zeros = whole ? 3 : 6;
  if (whole) {
    across.knots = {lo, hi};
    across.mults = {6, 6};
  } else {
    across.knots = {lo, side.next, hi};
    across.mults = {6, 3, 6};
  }
  const auto fill = [&](const std::array<double, 3>& c, std::vector<double>& g) {
    if (from_lo) {
      g = {c[0], c[1], c[2]};
      g.insert(g.end(), zeros, 0.0);
    } else {
      g.assign(zeros, 0.0);
      g.insert(g.end(), {c[2], c[1], c[0]});
    }
  };
  fill(c1, across.g1);
  fill(c2, across.g2);
  return across;
}

NCollection_Array1<double> real_array(const std::vector<double>& values) {
  NCollection_Array1<double> array(1, static_cast<int>(values.size()));
  for (std::size_t i = 0; i < values.size(); ++i) {
    array(static_cast<int>(i) + 1) = values[i];
  }
  return array;
}

NCollection_Array1<int> int_array(const std::vector<int>& values) {
  NCollection_Array1<int> array(1, static_cast<int>(values.size()));
  for (std::size_t i = 0; i < values.size(); ++i) {
    array(static_cast<int>(i) + 1) = values[i];
  }
  return array;
}

// The sum of two polynomial B-spline surfaces over the same parameter
// rectangle: each raised to the higher degrees and given the other's
// knots, then their poles added.
occ::handle<Geom_BSplineSurface> added(const occ::handle<Geom_BSplineSurface>& base,
                                       const occ::handle<Geom_BSplineSurface>& extra) {
  occ::handle<Geom_BSplineSurface> a = occ::down_cast<Geom_BSplineSurface>(base->Copy());
  occ::handle<Geom_BSplineSurface> b = occ::down_cast<Geom_BSplineSurface>(extra->Copy());
  const int udegree = std::max(a->UDegree(), b->UDegree());
  const int vdegree = std::max(a->VDegree(), b->VDegree());
  a->IncreaseDegree(udegree, vdegree);
  b->IncreaseDegree(udegree, vdegree);
  const double tolerance = Precision::PConfusion();
  a->InsertUKnots(b->UKnots(), b->UMultiplicities(), tolerance, false);
  a->InsertVKnots(b->VKnots(), b->VMultiplicities(), tolerance, false);
  b->InsertUKnots(a->UKnots(), a->UMultiplicities(), tolerance, false);
  b->InsertVKnots(a->VKnots(), a->VMultiplicities(), tolerance, false);
  if (a->NbUPoles() != b->NbUPoles() || a->NbVPoles() != b->NbVPoles()) {
    throw std::runtime_error("boundary surface: the correction toward a face does not match the surface's knots");
  }
  NCollection_Array2<gp_Pnt> poles(1, a->NbUPoles(), 1, a->NbVPoles());
  for (int i = 1; i <= a->NbUPoles(); ++i) {
    for (int j = 1; j <= a->NbVPoles(); ++j) {
      poles(i, j) = gp_Pnt(a->Pole(i, j).XYZ() + b->Pole(i, j).XYZ());
    }
  }
  return new Geom_BSplineSurface(poles, a->UKnots(), a->VKnots(), a->UMultiplicities(), a->VMultiplicities(),
                                 udegree, vdegree);
}

// What a side's continuity adds at the station `p` to the slope across the
// side and to the bending across it.
struct SideCorrection {
  gp_Vec slope;
  gp_Vec bend;
};

SideCorrection side_correction(const MetSide& met, const gp_Pnt& p, const gp_Vec& slope, const gp_Vec& bend) {
  SideCorrection correction{gp_Vec(0.0, 0.0, 0.0), gp_Vec(0.0, 0.0, 0.0)};
  if (met.plane) {
    // The slope onto the plane's normal, the bending off it (mitcad#6981).
    const gp_Vec normal(met.plane->Axis().Direction());
    correction.slope = normal * slope.Dot(normal) - slope;
    if (met.even_pace) {
      correction.bend = normal * -bend.Dot(normal);
    }
    return correction;
  }
  const FaceFrame frame = met_frame(met, p);
  // G1: the slope across into the face's tangent plane.
  correction.slope = frame.normal * -slope.Dot(frame.normal);
  if (met.continuity == Continuity::G2) {
    // G2: the bending across along the normal as the face's.
    correction.bend = frame.normal * (bending(frame, slope + correction.slope) - bend.Dot(frame.normal));
  }
  return correction;
}

// The surface corrected along one side so that it meets its faces, or
// leaves its plane, with the side's continuity (see above).
occ::handle<Geom_BSplineSurface> meet_side(const occ::handle<Geom_BSplineSurface>& surface, const MetSide& met) {
  const Side side = side_along(surface, met);
  const Bounds b = bounds_of(surface);
  const double a0 = side.fixed == 0 ? b.v1 : b.u1;
  const double a1 = side.fixed == 0 ? b.v2 : b.u2;
  const double lo = side.fixed == 0 ? b.u1 : b.v1;
  const double hi = side.fixed == 0 ? b.u2 : b.v2;
  const int n = station_count(GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(met.curve)));
  // The corrections are interpolated as points apart along a base row,
  // whose poles are taken off again (the fit is linear; a row of equal
  // vectors, a side already tangent, is no row of points).
  std::vector<std::vector<gp_Pnt>> rows(3);
  std::vector<double> params;
  for (int k = 0; k <= n; ++k) {
    const double a = k == n ? a1 : a0 + (a1 - a0) * k / n;
    const double u = side.fixed == 0 ? side.at : a;
    const double v = side.fixed == 0 ? a : side.at;
    gp_Pnt p;
    gp_Vec su, sv, suu, svv, suv;
    surface->D2(u, v, p, su, sv, suu, svv, suv);
    const gp_Vec slope = side.fixed == 0 ? su : sv;
    const gp_Vec bend = side.fixed == 0 ? suu : svv;
    const SideCorrection add = side_correction(met, p, slope, bend);
    const gp_Pnt base(static_cast<double>(k), 0.0, 0.0);
    rows[0].push_back(base);
    rows[1].push_back(base.Translated(add.slope));
    rows[2].push_back(base.Translated(add.bend));
    params.push_back(a);
  }
  const std::vector<occ::handle<Geom_BSplineCurve>> along = interpolate_rows(rows, params, false);
  const occ::handle<Geom_BSplineCurve>& base = along[0];
  const occ::handle<Geom_BSplineCurve>& e = along[1];
  const occ::handle<Geom_BSplineCurve>& f = along[2];
  if (e->NbPoles() != base->NbPoles() || f->NbPoles() != base->NbPoles()) {
    throw std::runtime_error("boundary surface: the corrections along a side do not match");
  }
  const Across across = across_side(side, lo, hi);
  const int na = static_cast<int>(across.g1.size());
  const int ns = e->NbPoles();
  const auto pole = [&](int i_across, int i_along) {
    const std::size_t k = static_cast<std::size_t>(i_across - 1);
    const gp_XYZ b = base->Pole(i_along).XYZ();
    return gp_Pnt((e->Pole(i_along).XYZ() - b) * across.g1[k] + (f->Pole(i_along).XYZ() - b) * across.g2[k]);
  };
  occ::handle<Geom_BSplineSurface> correction;
  if (side.fixed == 0) {
    NCollection_Array2<gp_Pnt> poles(1, na, 1, ns);
    for (int i = 1; i <= na; ++i) {
      for (int j = 1; j <= ns; ++j) {
        poles(i, j) = pole(i, j);
      }
    }
    correction = new Geom_BSplineSurface(poles, real_array(across.knots), e->Knots(), int_array(across.mults),
                                         e->Multiplicities(), 5, e->Degree());
  } else {
    NCollection_Array2<gp_Pnt> poles(1, ns, 1, na);
    for (int i = 1; i <= ns; ++i) {
      for (int j = 1; j <= na; ++j) {
        poles(i, j) = pole(j, i);
      }
    }
    correction = new Geom_BSplineSurface(poles, e->Knots(), real_array(across.knots), e->Multiplicities(),
                                         int_array(across.mults), e->Degree(), 5);
  }
  return added(surface, correction);
}

// Refused in words where the corrected surface no longer runs through a
// curve of the network (a crossing curve that does not leave a met face as
// the continuity asks where it starts), the farthest point painted;
// `planes` whether an outer curve leaves a plane at right angles.
void check_runs_through(const occ::handle<Geom_BSplineSurface>& surface,
                        const std::vector<occ::handle<Geom_BSplineCurve>>& curves,
                        const std::vector<std::string>& labels, bool planes) {
  ShapeAnalysis_Surface projection(surface);
  for (std::size_t c = 0; c < curves.size(); ++c) {
    const occ::handle<Geom_BSplineCurve>& curve = curves[c];
    double worst = 0.0;
    gp_Pnt where;
    for (int i = 0; i <= kCheckSteps; ++i) {
      const gp_Pnt p =
          curve->Value(curve->FirstParameter() + (curve->LastParameter() - curve->FirstParameter()) * i / kCheckSteps);
      projection.ValueOfUV(p, Precision::Confusion());
      if (projection.Gap() > worst) {
        worst = projection.Gap();
        where = p;
      }
    }
    if (worst > kNetwork && planes) {
      throw std::invalid_argument(placed_error(
          "boundary surface: a curve of the network does not leave a plane or a face that an outer curve meets as "
          "its continuity asks (at right angles to the plane, tangent to the face), so the surface cannot run "
          "through it and meet the plane or the face",
          "boundary surface: meeting the planes and faces would move the surface " + mm_text(worst) + " off " +
              labels[c] + at_text(where),
          {point_place(where)}));
    }
    if (worst > kNetwork) {
      throw std::invalid_argument(placed_error(
          "boundary surface: a curve of the network does not leave a face that an outer curve meets as its "
          "continuity asks (tangent for G1, also curved as the face for G2), so the surface cannot run through "
          "it and meet the face",
          "boundary surface: meeting the faces would move the surface " + mm_text(worst) + " off " + labels[c] +
              at_text(where),
          {point_place(where)}));
    }
  }
}

// Refused in words where a corrected side does not leave its plane at right
// angles (mitcad#6981): the slope across it more than kTangentTolerance off
// the plane's normal, or to one side of the plane here and to the other
// there, or nowhere out of the plane.
void check_square(const occ::handle<Geom_BSplineSurface>& surface, const MetSide& met) {
  const Side side = side_along(surface, met);
  const Bounds b = bounds_of(surface);
  const double a0 = side.fixed == 0 ? b.v1 : b.u1;
  const double a1 = side.fixed == 0 ? b.v2 : b.u2;
  const gp_Vec normal(met.plane->Axis().Direction());
  const int n = 2 * station_count(GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(met.curve)));
  double leaves = 0.0;
  gp_Pnt p;
  for (int k = 0; k <= n; ++k) {
    const double a = a0 + (a1 - a0) * k / n;
    gp_Vec su, sv;
    surface->D1(side.fixed == 0 ? side.at : a, side.fixed == 0 ? a : side.at, p, su, sv);
    const gp_Vec slope = side.fixed == 0 ? su : sv;
    if (slope.Magnitude() < 1.0e-9) {
      continue; // a corner where the curves of the way meet, or no slope
    }
    const double along = slope.Dot(normal);
    const double lean = std::atan2(slope.Crossed(normal).Magnitude(), std::abs(along));
    if (lean > kTangentTolerance) {
      throw_not_square(met.label, "it leaves " + std::to_string(lean) + " rad off the plane's normal", p);
    }
    if (along * leaves < 0.0) {
      throw_not_square(met.label, "it goes over to the other side of the plane", p);
    }
    leaves = along;
  }
  if (leaves == 0.0) {
    throw_not_square(met.label, "it runs along the plane", p);
  }
}

// Refused in words where a corrected side is left off its faces: more than
// kTangentTolerance off the face's tangent plane, or (G2) bent otherwise
// than the face by more than kBendingShare. `size` the network's size.
void check_met(const occ::handle<Geom_BSplineSurface>& surface, const MetSide& met, double size) {
  if (met.plane) {
    check_square(surface, met);
    return;
  }
  const Side side = side_along(surface, met);
  const Bounds b = bounds_of(surface);
  const double a0 = side.fixed == 0 ? b.v1 : b.u1;
  const double a1 = side.fixed == 0 ? b.v2 : b.u2;
  const int n = 2 * station_count(GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(met.curve)));
  for (int k = 0; k <= n; ++k) {
    const double a = a0 + (a1 - a0) * k / n;
    const double u = side.fixed == 0 ? side.at : a;
    const double v = side.fixed == 0 ? a : side.at;
    gp_Pnt p;
    gp_Vec su, sv, suu, svv, suv;
    surface->D2(u, v, p, su, sv, suu, svv, suv);
    const gp_Vec normal = su.Crossed(sv);
    if (normal.Magnitude() < 1.0e-12) {
      continue; // a collapsed corner has no normal to compare
    }
    const FaceFrame frame = met_frame(met, p);
    const double angle = normal.Normalized().Crossed(frame.normal).Magnitude();
    std::string off;
    if (angle > kTangentTolerance) {
      off = "its normal is " + std::to_string(std::asin(std::min(1.0, angle))) + " rad off the face's";
    } else if (met.continuity == Continuity::G2) {
      const gp_Vec slope = side.fixed == 0 ? su : sv;
      const gp_Vec bend = side.fixed == 0 ? suu : svv;
      const double speed2 = slope.SquareMagnitude();
      if (speed2 > 1.0e-18) {
        const double own = bend.Dot(frame.normal) / speed2;
        const double face = bending(frame, slope) / speed2;
        const double larger = std::max({std::abs(own), std::abs(face), 1.0 / std::max(size, 1.0e-9)});
        if (std::abs(own - face) > kBendingShare * larger) {
          off = "its curvature across is " + std::to_string(own) + " /mm, the face's " + std::to_string(face) +
                " /mm";
        }
      }
    }
    if (!off.empty()) {
      throw std::invalid_argument(placed_error(
          "boundary surface: the surface could not be made to meet a face as the continuity of its curve asks",
          "boundary surface: along " + met.label + " " + off + at_text(p), {point_place(p)}));
    }
  }
}

// The outer curves among `curves` (the first and the last of a way) that
// meet a face or leave a plane at right angles; an inner one with a
// continuity is refused. `crossed` whether curves cross these.
void add_met(std::vector<MetSide>& met, const std::vector<BoundaryCurve>& curves,
             const std::vector<occ::handle<Geom_BSplineCurve>>& splines, bool one_way, bool crossed) {
  for (std::size_t i = 0; i < curves.size(); ++i) {
    const BoundaryCurve& curve = curves[i];
    if (curve.continuity == Continuity::G0) {
      continue;
    }
    const bool first = i == 0;
    const bool last = i + 1 == curves.size();
    if (!first && !last) {
      throw std::invalid_argument("boundary surface: an inner curve of a network has no continuity: the surface "
                                  "runs through it on both sides");
    }
    if (curve.kind == BoundaryCurve::Kind::Point) {
      throw std::invalid_argument("boundary surface: a point of a network has no continuity");
    }
    MetSide side;
    side.curve = splines[i];
    side.next = splines[first ? 1 : i - 1];
    side.continuity = curve.continuity;
    side.label = network_label(one_way, i, curve);
    if (curve.normal_to) {
      side.plane = curve.normal_to;
      side.even_pace = curve.continuity == Continuity::G2 && !crossed;
      require_in_plane(GeomAdaptor_Curve(side.curve), *side.plane, side.label);
    } else {
      side.faces = met_faces(curve);
    }
    met.push_back(std::move(side));
  }
}

// The network's surface meeting the faces of its outer curves (`met`),
// side by side, then checked: every curve of `through` still on it, every
// side on its faces as asked.
occ::handle<Geom_BSplineSurface> meeting_faces(const occ::handle<Geom_BSplineSurface>& surface,
                                               const std::vector<MetSide>& met,
                                               const std::vector<occ::handle<Geom_BSplineCurve>>& through,
                                               const std::vector<std::string>& labels) {
  occ::handle<Geom_BSplineSurface> result = detail::polynomial_surface(surface, kNetwork);
  for (const MetSide& side : met) {
    result = meet_side(result, side);
  }
  const bool planes = std::any_of(met.begin(), met.end(), [](const MetSide& side) { return side.plane.has_value(); });
  check_runs_through(result, through, labels, planes);
  Bnd_Box box;
  for (const occ::handle<Geom_BSplineCurve>& curve : through) {
    for (int i = 0; i <= 8; ++i) {
      box.Add(curve->Value(curve->FirstParameter() + (curve->LastParameter() - curve->FirstParameter()) * i / 8));
    }
  }
  const double size = box.IsVoid() ? 1.0 : std::sqrt(box.SquareExtent());
  for (const MetSide& side : met) {
    check_met(result, side, size);
  }
  return result;
}

ShapePtr network(const std::string& feature, const std::vector<BoundaryCurve>& u,
                 const std::vector<BoundaryCurve>& v) {
  if (u.size() < 2) {
    throw std::invalid_argument("boundary surface: a network needs two curves or more one way");
  }
  if (v.size() == 1) {
    throw std::invalid_argument("boundary surface: the crossing curves must be two or more");
  }
  std::vector<Chain> keep;
  // An outer curve that meets a face (mitcad#4571).
  const auto meets = [](const BoundaryCurve& curve) { return curve.continuity != Continuity::G0; };
  const bool meeting = std::any_of(u.begin(), u.end(), meets) || std::any_of(v.begin(), v.end(), meets);
  // One that leaves a plane at right angles (mitcad#6981).
  const auto leaves = [](const BoundaryCurve& curve) {
    return curve.normal_to.has_value() && curve.continuity != Continuity::G0;
  };
  const bool square = std::any_of(u.begin(), u.end(), leaves) || std::any_of(v.begin(), v.end(), leaves);
  for (std::size_t i = 0; i < u.size(); ++i) {
    if (u[i].kind == BoundaryCurve::Kind::Point && v.empty() && i != 0 && i + 1 != u.size()) {
      throw std::invalid_argument("boundary surface: only the first or the last curve can be a point");
    }
  }
  const auto is_point = [](const BoundaryCurve& curve) { return curve.kind == BoundaryCurve::Kind::Point; };
  if (!v.empty() && (std::any_of(u.begin(), u.end(), is_point) || std::any_of(v.begin(), v.end(), is_point))) {
    throw std::invalid_argument("boundary surface: a network with crossing curves has no points");
  }
  const NetworkCurves curves = network_curves(u, v, square, meeting, keep);
  if (v.empty()) {
    BRepOffsetAPI_ThruSections loft(false, false, 1.0e-6);
    loft.CheckCompatibility(false);
    // Each curve as lofted (null for a point), for the faces it meets.
    const std::vector<occ::handle<Geom_BSplineCurve>>& sections = curves.ways;
    std::vector<occ::handle<Geom_BSplineCurve>> lofted;
    std::vector<std::string> labels;
    for (std::size_t i = 0; i < u.size(); ++i) {
      const BoundaryCurve& curve = u[i];
      if (curve.kind == BoundaryCurve::Kind::Point) {
        loft.AddVertex(BRepBuilderAPI_MakeVertex(curve.point).Vertex());
        continue;
      }
      const occ::handle<Geom_BSplineCurve>& section = sections[i];
      lofted.push_back(section);
      labels.push_back(network_label(true, i, curve));
      const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(section).Edge();
      loft.AddWire(BRepBuilderAPI_MakeWire(edge).Wire());
    }
    detail::build(loft);
    if (!loft.IsDone()) {
      throw std::runtime_error("boundary surface: the curves could not be lofted");
    }
    TopExp_Explorer faces(loft.Shape(), TopAbs_FACE);
    if (!faces.More()) {
      throw std::runtime_error("boundary surface: the loft made no face");
    }
    const TopoDS_Face face = TopoDS::Face(faces.Current());
    faces.Next();
    if (faces.More()) {
      throw std::runtime_error("boundary surface: the loft made more than one face");
    }
    if (!meeting) {
      return one_face(feature, "boundary", face);
    }
    // The loft's surface over the face's bounds, met to the faces.
    std::vector<MetSide> met;
    add_met(met, u, sections, true, false);
    // A B-spline of its own (the face's surface is not changed).
    double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    const occ::handle<Geom_BSplineSurface> surface = GeomConvert::SurfaceToBSplineSurface(
        new Geom_RectangularTrimmedSurface(BRep_Tool::Surface(face), u1, u2, v1, v2));
    return one_face(feature, "boundary", face_of(meeting_faces(surface, met, lofted, labels)));
  }
  std::vector<occ::handle<Geom_BSplineCurve>> parts;
  const occ::handle<Geom_BSplineSurface> surface = network_surface(u, v, curves.ways, curves.across, parts);
  if (!meeting) {
    return one_face(feature, "boundary", face_of(surface));
  }
  // The curves as the surface runs through them: the ways' first.
  const std::vector<occ::handle<Geom_BSplineCurve>> way_parts(parts.begin(),
                                                              parts.begin() + static_cast<std::ptrdiff_t>(u.size()));
  const std::vector<occ::handle<Geom_BSplineCurve>> across_parts(parts.begin() + static_cast<std::ptrdiff_t>(u.size()),
                                                                 parts.end());
  std::vector<MetSide> met;
  add_met(met, u, way_parts, true, true);
  add_met(met, v, across_parts, false, true);
  std::vector<std::string> labels;
  for (std::size_t i = 0; i < u.size(); ++i) {
    labels.push_back(network_label(true, i, u[i]));
  }
  for (std::size_t j = 0; j < v.size(); ++j) {
    labels.push_back(network_label(false, j, v[j]));
  }
  return one_face(feature, "boundary", face_of(meeting_faces(surface, met, parts, labels)));
}

// --- Match Surface and Fair Surface

// The face's parameters as (s, t) in [0, 1]^2: s along a side, t from it
// to the opposite side.
struct SideMap {
  double u0 = 0, v0 = 0;   // (s, t) = (0, 0)
  gp_Vec2d along, across; // d(u, v)/ds, d(u, v)/dt

  gp_Pnt2d uv(double s, double t) const {
    return gp_Pnt2d(u0 + along.X() * s + across.X() * t, v0 + along.Y() * s + across.Y() * t);
  }
};

SideMap side_map(int side, double u1, double u2, double v1, double v2) {
  const double du = u2 - u1;
  const double dv = v2 - v1;
  switch (side) {
  case 0: // u = u1
    return {u1, v1, gp_Vec2d(0, dv), gp_Vec2d(du, 0)};
  case 1: // u = u2
    return {u2, v1, gp_Vec2d(0, dv), gp_Vec2d(-du, 0)};
  case 2: // v = v1
    return {u1, v1, gp_Vec2d(du, 0), gp_Vec2d(0, dv)};
  default: // v = v2
    return {u1, v2, gp_Vec2d(du, 0), gp_Vec2d(0, -dv)};
  }
}

// The point and the derivatives along t of the face at (s, t).
struct Sample {
  gp_Pnt p;
  gp_Vec dt;
  gp_Vec dtt;
};

Sample sample(const BRepAdaptor_Surface& surface, const SideMap& map, double s, double t) {
  const gp_Pnt2d uv = map.uv(s, t);
  gp_Pnt p;
  gp_Vec du, dv, duu, dvv, duv;
  surface.D2(uv.X(), uv.Y(), p, du, dv, duu, dvv, duv);
  const double bx = map.across.X();
  const double by = map.across.Y();
  return {p, du * bx + dv * by, duu * (bx * bx) + duv * (2.0 * bx * by) + dvv * (by * by)};
}

// Quintic Hermite bases on [0, 1]: h0 is 1 at 0, h1 has slope 1 there, h2
// a second derivative of 1; all three and their first two derivatives are
// 0 at 1, h1 and h2 are 0 at 0, as are h0's derivatives.
double h0(double t) { return 1.0 - 10.0 * t * t * t + 15.0 * t * t * t * t - 6.0 * t * t * t * t * t; }
double h1(double t) { return t - 6.0 * t * t * t + 8.0 * t * t * t * t - 3.0 * t * t * t * t * t; }
double h2(double t) { return 0.5 * (t * t - 3.0 * t * t * t + 3.0 * t * t * t * t - t * t * t * t * t); }

TopoDS_Face matched_face(const TopoDS_Face& face, const Chain& target, Continuity continuity) {
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const BRepAdaptor_Surface surface(face);
  // The side nearest the chain.
  int side = -1;
  double best = 0.0;
  for (int k = 0; k < 4; ++k) {
    const SideMap map = side_map(k, u1, u2, v1, v2);
    double sum = 0.0;
    for (int i = 0; i <= 8; ++i) {
      const gp_Pnt2d uv = map.uv(i / 8.0, 0.0);
      BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(surface.Value(uv.X(), uv.Y())).Vertex(),
                                          target.wire);
      if (!distance.IsDone()) {
        throw std::runtime_error("match surface: the distance to the chain could not be measured");
      }
      sum += distance.Value();
    }
    if (side < 0 || sum < best) {
      side = k;
      best = sum;
    }
  }
  const SideMap map = side_map(side, u1, u2, v1, v2);
  const bool with_face = continuity != Continuity::G0;
  const int n = station_count(target.length);
  const gp_Pnt start = sample(surface, map, 0.0, 0.0).p;
  const gp_Pnt end = sample(surface, map, 1.0, 0.0).p;
  const std::vector<Station> ends = stations(target, 1, false);
  const bool reverse = start.Distance(ends[1].point) + end.Distance(ends[0].point) <
                       start.Distance(ends[0].point) + end.Distance(ends[1].point);
  if (closed(target)) {
    throw std::invalid_argument("unsupported: match surface to a closed chain of edges");
  }
  const std::vector<Station> seam = stations(target, n, with_face, reverse ? 1.0 : 0.0, reverse);
  std::vector<double> s_params;
  std::vector<double> t_params;
  for (int i = 0; i <= n; ++i) {
    s_params.push_back(static_cast<double>(i) / n);
  }
  for (int j = 0; j <= kRows; ++j) {
    t_params.push_back(static_cast<double>(j) / kRows);
  }
  // The corrections along the seam: position, slope and bending across.
  std::vector<gp_Vec> d(static_cast<std::size_t>(n + 1));
  std::vector<gp_Vec> e(static_cast<std::size_t>(n + 1));
  std::vector<gp_Vec> f(static_cast<std::size_t>(n + 1));
  std::vector<std::vector<gp_Pnt>> rows(static_cast<std::size_t>(kRows + 3), std::vector<gp_Pnt>(static_cast<std::size_t>(n + 1)));
  for (int i = 0; i <= n; ++i) {
    const std::size_t k = static_cast<std::size_t>(i);
    const Sample at = sample(surface, map, s_params[k], 0.0);
    const Station& to = seam[k];
    d[k] = gp_Vec(at.p, to.point);
    if (with_face) {
      const double speed = at.dt.Magnitude();
      e[k] = to.out * speed - at.dt;
      if (continuity == Continuity::G2) {
        f[k] = to.normal * (to.curvature * speed * speed - at.dtt.Dot(to.normal));
      }
    }
    for (int j = 0; j <= kRows; ++j) {
      const double t = t_params[static_cast<std::size_t>(j)];
      const Sample here = sample(surface, map, s_params[k], t);
      rows[static_cast<std::size_t>(j)][k] =
          here.p.Translated(d[k] * h0(t) + e[k] * h1(t) + f[k] * h2(t));
    }
    // The slopes across at both sides, fitted as the sides moved by them
    // (the fit is linear: their poles less the sides' are the slopes'; a
    // row of equal vectors is no row of points).
    const gp_Vec slope0 = at.dt + e[k];
    const gp_Vec slope1 = sample(surface, map, s_params[k], 1.0).dt;
    rows[static_cast<std::size_t>(kRows + 1)][k] = rows.front()[k].Translated(slope0);
    rows[static_cast<std::size_t>(kRows + 2)][k] = rows[static_cast<std::size_t>(kRows)][k].Translated(slope1);
  }
  // Each row through its points (the same knots along s), then each column
  // of their poles through t, its slopes at both ends given.
  const std::vector<occ::handle<Geom_BSplineCurve>> along = interpolate_rows(rows, s_params, false);
  const int np = along.front()->NbPoles();
  std::vector<std::vector<gp_Pnt>> columns(static_cast<std::size_t>(np), std::vector<gp_Pnt>(static_cast<std::size_t>(kRows + 1)));
  std::vector<std::pair<gp_Vec, gp_Vec>> slopes;
  for (int p = 1; p <= np; ++p) {
    for (int j = 0; j <= kRows; ++j) {
      columns[static_cast<std::size_t>(p - 1)][static_cast<std::size_t>(j)] = along[static_cast<std::size_t>(j)]->Pole(p);
    }
    slopes.emplace_back(gp_Vec(along.front()->Pole(p), along[static_cast<std::size_t>(kRows + 1)]->Pole(p)),
                        gp_Vec(along[static_cast<std::size_t>(kRows)]->Pole(p),
                               along[static_cast<std::size_t>(kRows + 2)]->Pole(p)));
  }
  const std::vector<occ::handle<Geom_BSplineCurve>> across = interpolate_rows(columns, t_params, false, slopes);
  // Poles (s, t): column p's pole q.
  const occ::handle<Geom_BSplineCurve>& first_row = along.front();
  const occ::handle<Geom_BSplineCurve>& first_column = across.front();
  NCollection_Array2<gp_Pnt> poles(1, np, 1, first_column->NbPoles());
  for (int p = 1; p <= np; ++p) {
    for (int q = 1; q <= first_column->NbPoles(); ++q) {
      poles(p, q) = across[static_cast<std::size_t>(p - 1)]->Pole(q);
    }
  }
  const occ::handle<Geom_BSplineSurface> rebuilt =
      new Geom_BSplineSurface(poles, first_row->Knots(), first_column->Knots(), first_row->Multiplicities(),
                              first_column->Multiplicities(), first_row->Degree(), first_column->Degree());
  TopoDS_Face result = face_of(rebuilt);
  // Facing as the face did.
  gp_Pnt p;
  gp_Vec a, b;
  const gp_Pnt2d mid = map.uv(0.5, 0.5);
  surface.D1(mid.X(), mid.Y(), p, a, b);
  gp_Vec was = a.Crossed(b);
  if (face.Orientation() == TopAbs_REVERSED) {
    was.Reverse();
  }
  gp_Vec du, dv;
  rebuilt->D1(0.5, 0.5, p, du, dv);
  if (du.Crossed(dv).Dot(was) < 0.0) {
    result.Reverse();
  }
  return result;
}

// The control net faired in place (see Fairing); true when it moved.
bool fair_net(Geom_BSplineSurface& surface, const Fairing& fairing) {
  const int nu = surface.NbUPoles();
  const int nv = surface.NbVPoles();
  const int fixed = fairing.keep_edges ? 2 : 1;
  if (nu <= 2 * fixed || nv <= 2 * fixed) {
    return false;
  }
  std::vector<std::vector<gp_XYZ>> net(static_cast<std::size_t>(nu), std::vector<gp_XYZ>(static_cast<std::size_t>(nv)));
  for (int i = 0; i < nu; ++i) {
    for (int j = 0; j < nv; ++j) {
      net[static_cast<std::size_t>(i)][static_cast<std::size_t>(j)] = surface.Pole(i + 1, j + 1).XYZ();
    }
  }
  const std::vector<std::vector<gp_XYZ>> original = net;
  const auto inner = [&](int i, int j) { return i > 0 && j > 0 && i < nu - 1 && j < nv - 1; };
  const auto movable = [&](int i, int j) { return i >= fixed && j >= fixed && i < nu - fixed && j < nv - fixed; };
  const double step = 0.25 * fairing.strength;
  for (int it = 0; it < fairing.iterations; ++it) {
    // The net's Laplacian at inner points (0 on the boundary), then its
    // Laplacian: a step down the bending energy.
    std::vector<std::vector<gp_XYZ>> lap(static_cast<std::size_t>(nu), std::vector<gp_XYZ>(static_cast<std::size_t>(nv)));
    const auto at = [&](const std::vector<std::vector<gp_XYZ>>& grid, int i, int j) -> const gp_XYZ& {
      return grid[static_cast<std::size_t>(i)][static_cast<std::size_t>(j)];
    };
    for (int i = 1; i < nu - 1; ++i) {
      for (int j = 1; j < nv - 1; ++j) {
        lap[static_cast<std::size_t>(i)][static_cast<std::size_t>(j)] =
            (at(net, i - 1, j) + at(net, i + 1, j) + at(net, i, j - 1) + at(net, i, j + 1)) * 0.25 - at(net, i, j);
      }
    }
    for (int i = 0; i < nu; ++i) {
      for (int j = 0; j < nv; ++j) {
        if (!movable(i, j) || !inner(i, j)) {
          continue;
        }
        const gp_XYZ bilap =
            (at(lap, i - 1, j) + at(lap, i + 1, j) + at(lap, i, j - 1) + at(lap, i, j + 1)) * 0.25 - at(lap, i, j);
        gp_XYZ moved = at(net, i, j) - bilap * step;
        const gp_XYZ from = at(original, i, j);
        const gp_XYZ offset = moved - from;
        const double length = offset.Modulus();
        if (length > fairing.tolerance) {
          moved = from + offset * (fairing.tolerance / length);
        }
        net[static_cast<std::size_t>(i)][static_cast<std::size_t>(j)] = moved;
      }
    }
  }
  bool changed = false;
  for (int i = 0; i < nu; ++i) {
    for (int j = 0; j < nv; ++j) {
      const gp_XYZ& p = net[static_cast<std::size_t>(i)][static_cast<std::size_t>(j)];
      if ((p - original[static_cast<std::size_t>(i)][static_cast<std::size_t>(j)]).Modulus() > 0.0) {
        changed = true;
        surface.SetPole(i + 1, j + 1, gp_Pnt(p));
      }
    }
  }
  return changed;
}

// The face of a B-spline surface faired, or a null face when it is of
// another type or nothing moved.
TopoDS_Face faired_face(const Shape& body, int f, const Fairing& fairing) {
  const TopoDS_Face& face = body.face(f);
  const BRepAdaptor_Surface adaptor(face);
  if (adaptor.GetType() != GeomAbs_BSplineSurface && adaptor.GetType() != GeomAbs_BezierSurface) {
    return TopoDS_Face();
  }
  if (!detail::natural(face)) {
    const std::string why = ", which is not bounded by its surface's parameter range alone";
    throw std::invalid_argument(face_error(detail::primary_name(body, f), "unsupported: fair surface of a face" + why,
                                           "unsupported: fair surface of face " + detail::primary_name(body, f) + why));
  }
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  occ::handle<Geom_BSplineSurface> net = GeomConvert::SurfaceToBSplineSurface(surface);
  net = occ::down_cast<Geom_BSplineSurface>(net->Copy());
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  net->Segment(u1, u2, v1, v2);
  if (!fair_net(*net, fairing)) {
    return TopoDS_Face();
  }
  if (!location.IsIdentity()) {
    net = occ::down_cast<Geom_BSplineSurface>(net->Transformed(location.Transformation()));
  }
  BRepBuilderAPI_MakeFace make(net, u1, u2, v1, v2, 1.0e-7);
  if (!make.IsDone()) {
    throw std::runtime_error("fair surface: the faired surface makes no face");
  }
  TopoDS_Face result = make.Face();
  if (face.Orientation() == TopAbs_REVERSED) {
    result.Reverse();
  }
  return result;
}

} // namespace

// Declared in sheet_faces.hpp, for Rebuild Surface too.
namespace detail {

std::pair<double, double> parameter_slack(const TopoDS_Face& face, double within) {
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  double tu = 1.0e-7 * std::max(1.0, u2 - u1);
  double tv = 1.0e-7 * std::max(1.0, v2 - v1);
  if (within > 0.0) {
    const BRepAdaptor_Surface surface(face, false);
    double fast_u = 0.0;
    double fast_v = 0.0;
    for (int i = 0; i <= 4; ++i) {
      for (int j = 0; j <= 4; ++j) {
        gp_Pnt p;
        gp_Vec du, dv;
        surface.D1(u1 + (u2 - u1) * i / 4, v1 + (v2 - v1) * j / 4, p, du, dv);
        fast_u = std::max(fast_u, du.Magnitude());
        fast_v = std::max(fast_v, dv.Magnitude());
      }
    }
    // Never a share of the face that could be a part cut off it.
    tu = fast_u > 0.0 ? std::max(tu, std::min(within / fast_u, 1.0e-3 * (u2 - u1))) : tu;
    tv = fast_v > 0.0 ? std::max(tv, std::min(within / fast_v, 1.0e-3 * (v2 - v1))) : tv;
  }
  return {tu, tv};
}

bool natural(const TopoDS_Face& face, double within) {
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const auto [tu, tv] = parameter_slack(face, within);
  int wires = 0;
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    ++wires;
  }
  if (wires != 1) {
    return false;
  }
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (pcurve.IsNull()) {
      return false;
    }
    std::array<bool, 4> on{true, true, true, true};
    for (int i = 0; i <= 4; ++i) {
      const gp_Pnt2d uv = pcurve->Value(first + (last - first) * i / 4);
      on[0] = on[0] && std::abs(uv.X() - u1) <= tu;
      on[1] = on[1] && std::abs(uv.X() - u2) <= tu;
      on[2] = on[2] && std::abs(uv.Y() - v1) <= tv;
      on[3] = on[3] && std::abs(uv.Y() - v2) <= tv;
    }
    if (!on[0] && !on[1] && !on[2] && !on[3]) {
      return false;
    }
  }
  return true;
}

ShapePtr replaced(const Shape& body, const std::map<int, TopoDS_Face>& faces) {
  std::vector<TopoDS_Shape> parts;
  std::vector<Shape::NamedFace> named;
  for (int f = 0; f < body.face_count(); ++f) {
    const auto found = faces.find(f);
    const TopoDS_Shape face = found == faces.end() ? TopoDS_Shape(body.face(f)) : TopoDS_Shape(found->second);
    parts.push_back(face);
    named.push_back({face, body.face_names(f)});
  }
  const Shape pieces(compound_of(parts), named);
  return stitch({&pieces}, kFaceSewing);
}

void require_sheet(const Shape& body, const char* what) {
  require_surfaces(body.occt(), what);
  if (TopExp_Explorer(body.occt(), TopAbs_SOLID).More()) {
    throw std::invalid_argument(std::string(what) + ": the body is a solid; only surface bodies are changed");
  }
}

} // namespace detail

ShapePtr blend_surface(const std::string& feature, const BlendEnd& from, const BlendEnd& to, bool reverse_pairing) {
  for (const BlendEnd* end : {&from, &to}) {
    if (end->chain.body == nullptr) {
      throw std::invalid_argument("blend surface: a side has no body");
    }
    detail::require_surfaces(end->chain.body->occt(), "blend surface");
    if (!(end->bulge > -1.0) || !std::isfinite(end->bulge)) {
      throw std::invalid_argument("blend surface: a bulge must be more than -1");
    }
  }
  return detail::run("blend surface", [&] { return blend(feature, from, to, reverse_pairing); });
}

ShapePtr boundary_fill(const std::string& feature, const std::vector<BoundaryCurve>& loop,
                       const std::vector<BoundaryCurve>& guides) {
  if (loop.empty()) {
    throw std::invalid_argument("boundary surface: a boundary loop needs its curves");
  }
  for (const BoundaryCurve& guide : guides) {
    if (guide.kind != BoundaryCurve::Kind::Curves || guide.curves.empty()) {
      throw std::invalid_argument("boundary surface: a guide curve of a boundary loop is sketch curves");
    }
  }
  return detail::run("boundary surface", [&] { return fill(feature, loop, guides); });
}

ShapePtr boundary_network(const std::string& feature, const std::vector<BoundaryCurve>& u,
                          const std::vector<BoundaryCurve>& v) {
  return detail::run("boundary surface", [&] { return network(feature, u, v); });
}

ShapePtr match_surface(const Shape& body, const std::string& face, const EdgeChain& target,
                       Continuity continuity) {
  detail::require_sheet(body, "match surface");
  return detail::run("match surface", [&] {
    int f = 0;
    if (face.empty()) {
      if (body.face_count() != 1) {
        throw std::invalid_argument("match surface: the body has " + std::to_string(body.face_count()) +
                                    " faces; name the one to match");
      }
    } else {
      const std::vector<int> found = detail::resolve_faces(body, {face}, "face");
      if (found.size() != 1) {
        const std::string pieces = " is in " + std::to_string(found.size()) + " pieces";
        throw std::invalid_argument(
            face_error(face, "match surface: the face" + pieces, "match surface: face " + face + pieces));
      }
      f = found.front();
    }
    if (!detail::natural(body.face(f))) {
      const std::string why = ", which is not bounded by its surface's parameter range alone";
      const std::string name = detail::primary_name(body, f);
      throw std::invalid_argument(face_error(name, "unsupported: match surface of a face" + why,
                                             "unsupported: match surface of face " + name + why));
    }
    const Chain chain = chain_of(target, continuity != Continuity::G0, "match surface");
    return detail::replaced(body, {{f, matched_face(body.face(f), chain, continuity)}});
  });
}

ShapePtr fair_surface(const Shape& body, const std::vector<std::string>& faces, const Fairing& fairing) {
  detail::require_sheet(body, "fair surface");
  if (!(fairing.strength > 0.0 && fairing.strength <= 1.0)) {
    throw std::invalid_argument("fair surface: the strength must be more than 0 and at most 1");
  }
  if (fairing.iterations < 1) {
    throw std::invalid_argument("fair surface: at least one iteration");
  }
  detail::require_positive("the fairing tolerance", fairing.tolerance);
  return detail::run("fair surface", [&] {
    std::vector<int> picked;
    if (faces.empty()) {
      for (int f = 0; f < body.face_count(); ++f) {
        picked.push_back(f);
      }
    } else {
      picked = detail::resolve_faces(body, faces, "faces");
    }
    std::map<int, TopoDS_Face> faired;
    for (const int f : picked) {
      const TopoDS_Face face = faired_face(body, f, fairing);
      if (!face.IsNull()) {
        faired[f] = face;
      }
    }
    if (faired.empty()) {
      return std::make_shared<Shape>(body);
    }
    return detail::replaced(body, faired);
  });
}

} // namespace mitcad::geometry
