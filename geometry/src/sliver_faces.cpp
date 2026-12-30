// SPDX-License-Identifier: MIT
// Faces narrower than a tolerance taken out of a stored body, their sides
// sewn into one edge (mitcad#4822; sliver_faces.hpp).

#include "mitcad/geometry/sliver_faces.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <iomanip>
#include <limits>
#include <memory>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <Approx_CurveOnSurface.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BndLib_Add3dCurve.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <GeomProjLib.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_Curve.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "history.hpp"
#include "narrow_faces.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// Points sampled along each edge of a face, its ends included.
constexpr int kSamples = 16;
// Faces up to this many times the tolerance wide are listed as kept.
constexpr double kListedWidths = 4.0;

using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// One edge of a face's boundary: its curve, and its box widened by the
// largest distance asked about.
struct BoundaryEdge {
  occ::handle<BRepAdaptor_Curve> curve;
  Bnd_Box box;
};

// A face narrower than the limit asked about.
struct Band {
  // The largest distance of a point of its boundary from its other edges:
  // between its edges' curves on its surface where `on_face`, else between
  // their 3D curves.
  double width = 0.0;
  // Half its perimeter.
  double length = 0.0;
  // Its area.
  double area = 0.0;
  // Measured on the face (mitcad#5157): its edges' 3D curves lie off it by
  // more than the tolerance and give a wider band than its own outline.
  bool on_face = false;
  // Then the width between the 3D curves, or the limit asked about where
  // they are farther apart than that somewhere (`curves_over`).
  double curves_width = 0.0;
  bool curves_over = false;
};

// The distance from `p` to the edge's curve; infinite where the point lies
// outside the edge's widened box (farther than the limit it was widened by).
double distance_to(const BoundaryEdge& edge, const gp_Pnt& p) {
  if (edge.box.IsOut(p)) {
    return std::numeric_limits<double>::infinity();
  }
  const ShapeAnalysis_Curve analysis;
  gp_Pnt nearest;
  double parameter = 0.0;
  return analysis.Project(*edge.curve, p, Precision::Confusion(), nearest, parameter, true);
}

// The edges of the face's boundary with their curves: with `on_face`, each
// edge's curve on the face's surface (its pcurve; the 3D curve for an edge
// without one), else its 3D curve. Each box holds the edge (its 3D curve
// widened by its tolerance) and the curve measured, widened by `limit`.
std::vector<BoundaryEdge> boundary_of(const TopoDS_Face& face, double limit, bool on_face) {
  ShapeMap edges;
  TopExp::MapShapes(face, TopAbs_EDGE, edges);
  std::vector<BoundaryEdge> boundary;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    BoundaryEdge entry;
    double first = 0.0;
    double last = 0.0;
    BRepBndLib::Add(edge, entry.box, false);
    if (on_face && !BRep_Tool::CurveOnSurface(edge, face, first, last).IsNull()) {
      entry.curve = new BRepAdaptor_Curve(edge, face);
      // (The curve on the face of a sliver may lie off the 3D curve by more
      // than the edge's tolerance.)
      BndLib_Add3dCurve::Add(*entry.curve, BRep_Tool::Tolerance(edge), entry.box);
    } else {
      entry.curve = new BRepAdaptor_Curve(edge);
    }
    entry.box.Enlarge(limit);
    boundary.push_back(entry);
  }
  return boundary;
}

// The largest distance from a point sampled along an edge of the boundary
// to the nearest other edge; none where a point is farther than `limit`.
std::optional<double> widest(const std::vector<BoundaryEdge>& boundary, double limit) {
  // The middles first: a face that is no band fails at its first edge's.
  std::vector<int> order;
  order.push_back(kSamples / 2);
  for (int k = 0; k <= kSamples; ++k) {
    if (k != kSamples / 2) {
      order.push_back(k);
    }
  }
  double width = 0.0;
  for (std::size_t i = 0; i < boundary.size(); ++i) {
    const BRepAdaptor_Curve& curve = *boundary[i].curve;
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    for (const int k : order) {
      const gp_Pnt p = curve.Value(first + (last - first) * k / kSamples);
      double nearest = std::numeric_limits<double>::infinity();
      for (std::size_t j = 0; j < boundary.size() && nearest > 0.0; ++j) {
        if (j != i) {
          nearest = std::min(nearest, distance_to(boundary[j], p));
        }
      }
      if (!(nearest <= limit)) {
        return std::nullopt;
      }
      width = std::max(width, nearest);
    }
  }
  return width;
}

// Whether an edge of the face has a tolerance over `tolerance`: its 3D curve
// may lie off the face farther than that.
bool loose_edges(const TopoDS_Face& face, double tolerance) {
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (!BRep_Tool::Degenerated(edge) && BRep_Tool::Tolerance(edge) > tolerance) {
      return true;
    }
  }
  return false;
}

// The face as a band no wider than `limit`: every point sampled along every
// edge of its boundary within `limit` of another of its edges, and its area
// at most `limit` times half its perimeter. The width is measured between
// the edges' 3D curves; where that finds no band within `tolerance` and an
// edge's tolerance is over `tolerance` (its 3D curve may lie off the face
// farther than the band is wide, mitcad#5157), it is measured on the face
// too, between the edges' curves on its surface (the face's own outline),
// and the narrower of the two counts. None for a face that is wider
// somewhere, or that has fewer than two edges with curves.
std::optional<Band> band_of(const TopoDS_Face& face, double tolerance, double limit) {
  const std::vector<BoundaryEdge> curves = boundary_of(face, limit, false);
  if (curves.size() < 2) {
    return std::nullopt;
  }
  std::optional<double> width = widest(curves, limit);
  Band band;
  if (!(width && *width <= tolerance) && loose_edges(face, tolerance)) {
    const std::optional<double> outline = widest(boundary_of(face, limit, true), limit);
    if (outline && !(width && *outline >= *width)) {
      band.on_face = true;
      band.curves_width = width ? *width : limit;
      band.curves_over = !width;
      width = outline;
    }
  }
  if (!width) {
    return std::nullopt;
  }
  band.width = *width;
  GProp_GProps area;
  BRepGProp::SurfaceProperties(face, area);
  GProp_GProps perimeter;
  BRepGProp::LinearProperties(face, perimeter);
  band.length = 0.5 * perimeter.Mass();
  band.area = std::abs(area.Mass());
  if (!(band.length > 0.0) || band.area > limit * band.length) {
    return std::nullopt;
  }
  return band;
}

// The band's edges whose 3D curves lie off it by more than `tolerance` get
// 3D curves along the band's own outline (their curves on its surface,
// approximated within a tenth of the tolerance), so that the sewing joins
// the band's sides where the band measured narrow (mitcad#5157). Each edge
// keeps its tolerance. Only on the copy the new body is made of.
void curves_onto(const TopoDS_Face& face, double tolerance) {
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(forward);
  if (surface.IsNull()) {
    return;
  }
  ShapeMap edges;
  TopExp::MapShapes(forward, TopAbs_EDGE, edges);
  BRep_Builder builder;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::Tolerance(edge) <= tolerance ||
        BRep_Tool::IsClosed(edge, forward)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, forward, first, last);
    if (pcurve.IsNull() || !(last > first)) {
      continue;
    }
    Approx_CurveOnSurface approx(new Geom2dAdaptor_Curve(pcurve, first, last), new GeomAdaptor_Surface(surface),
                                 first, last, 0.1 * tolerance);
    approx.Perform(1000, 14, GeomAbs_C1, true, false);
    // The edge keeps its curve where the new one is not on the outline
    // within the tolerance (mitcad#7052).
    if (!approx.IsDone() || !approx.HasResult() || !(approx.MaxError3d() <= tolerance) ||
        approx.Curve3d().IsNull()) {
      continue;
    }
    builder.UpdateEdge(edge, approx.Curve3d(), BRep_Tool::Tolerance(edge));
    builder.Range(edge, first, last, true);
  }
}

// A length for the trace's lines, four digits.
std::string mm(double value) {
  std::ostringstream text;
  text << std::setprecision(4) << value;
  return text.str();
}

// The trace's line of a band: what was done with it, its width (and where
// it was measured on the face, the width between its edges' 3D curves),
// length and area, and why it was kept.
std::string line(const char* what, const Band& band, const char* why) {
  std::string width = mm(band.width) + " mm wide";
  if (band.on_face) {
    width += " on its face (";
    width += (band.curves_over ? "over " : "") + mm(band.curves_width) + " mm between its edges' 3D curves)";
  }
  return std::string(what) + ": a band " + width + " and " + mm(band.length) + " mm long, " + mm(band.area) +
         " mm2" + why + "\n";
}

// Whether a status of the list is a problem.
bool any_problem(const NCollection_List<BRepCheck_Status>& statuses) {
  for (const BRepCheck_Status status : statuses) {
    if (status != BRepCheck_NoError) {
      return true;
    }
  }
  return false;
}

// Whether the shape check of a solid finds a problem at `face`: on the face
// itself, or on a wire, edge or vertex of its boundary (on its own or as
// part of the face).
bool flagged(const BRepCheck_Analyzer& analyzer, const TopoDS_Face& face) {
  const occ::handle<BRepCheck_Result>& own = analyzer.Result(face);
  if (!own.IsNull() && any_problem(own->Status())) {
    return true;
  }
  for (const TopAbs_ShapeEnum type : {TopAbs_WIRE, TopAbs_EDGE, TopAbs_VERTEX}) {
    for (TopExp_Explorer it(face, type); it.More(); it.Next()) {
      const occ::handle<BRepCheck_Result>& result = analyzer.Result(it.Current());
      if (result.IsNull()) {
        continue;
      }
      if (any_problem(result->Status()) ||
          (result->IsStatusOnShape(face) && any_problem(result->StatusOnShape(face)))) {
        return true;
      }
    }
  }
  return false;
}

// Whether the sewing (its minimum tolerance `tolerance`) drops `edge` from
// a face it sews: the edge's 3D curve, at five points, within half the
// tolerance of its chord's middle, the sewing's own test.
bool dropped_by_sewing(const TopoDS_Edge& edge, double tolerance) {
  if (BRep_Tool::Degenerated(edge)) {
    return false;
  }
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull()) {
    return false;
  }
  constexpr int kPoints = 5;
  const gp_Pnt middle((curve->Value(first).XYZ() + curve->Value(last).XYZ()) * 0.5);
  double farthest = 0.0;
  for (int k = 0; k < kPoints; ++k) {
    const double at = first + (last - first) * k / (kPoints - 1);
    farthest = std::max(farthest, middle.Distance(curve->Value(at)));
  }
  return 2.0 * farthest <= tolerance;
}

// Where the body's own degenerated edges are (a cone's apex, a sphere's
// pole): their vertices' points and tolerances.
struct DegeneratedPoint {
  gp_Pnt point;
  double tolerance = 0.0;
};

std::vector<DegeneratedPoint> degenerated_points(const TopoDS_Shape& shape) {
  std::vector<DegeneratedPoint> points;
  ShapeMap edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    const TopoDS_Vertex vertex = TopExp::FirstVertex(edge);
    if (BRep_Tool::Degenerated(edge) && !vertex.IsNull()) {
      points.push_back({BRep_Tool::Pnt(vertex), BRep_Tool::Tolerance(vertex)});
    }
  }
  return points;
}

// The sewing keeps each edge it drops as a degenerated edge of its face, an
// edge of no length where the body had none (a band's end, a jog's edge on
// the top, the end of another narrow strip sewn with them). Such an edge is
// taken out of its wire, whose edges before and after it meet at the vertex
// the sewing merged its ends into (mitcad#5169). A degenerated edge within
// the sewing's `tolerance` of one of the body's own (`own`: a cone's apex, a
// sphere's pole) stays. (Whether the surface is singular there is no test:
// a strip as narrow as a jog counts as singular along its ends.) The wires
// are the sewing's own new ones (a wire holding a new edge), none of the
// body's.
void drop_sewn_degenerated(const TopoDS_Shape& shell, const std::vector<DegeneratedPoint>& own, double tolerance) {
  const auto body_had_one = [&](const TopoDS_Vertex& vertex) {
    const gp_Pnt p = BRep_Tool::Pnt(vertex);
    for (const DegeneratedPoint& at : own) {
      if (p.Distance(at.point) <= tolerance + at.tolerance + BRep_Tool::Tolerance(vertex)) {
        return true;
      }
    }
    return false;
  };
  BRep_Builder builder;
  for (TopExp_Explorer f(shell, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    for (TopoDS_Iterator w(face, false, false); w.More(); w.Next()) {
      if (w.Value().ShapeType() != TopAbs_WIRE) {
        continue;
      }
      // The edges as the wire gives them (its orientation and location
      // composed in), which is how the builder's Remove looks for them: in
      // a wire the face holds reversed (a STEP bound whose sense is false),
      // an edge as the wire stores it is found nowhere and stays.
      TopoDS_Shape wire = w.Value();
      std::vector<TopoDS_Shape> dropped;
      int kept = 0;
      for (TopoDS_Iterator e(wire); e.More(); e.Next()) {
        if (e.Value().ShapeType() != TopAbs_EDGE) {
          continue;
        }
        const TopoDS_Edge& edge = TopoDS::Edge(e.Value());
        if (!BRep_Tool::Degenerated(edge)) {
          ++kept;
          continue;
        }
        const TopoDS_Vertex vertex = TopExp::FirstVertex(edge);
        if (vertex.IsNull() || body_had_one(vertex)) {
          ++kept;
          continue;
        }
        dropped.push_back(e.Value());
      }
      if (dropped.empty() || kept == 0) {
        continue;
      }
      wire.Free(true);
      for (const TopoDS_Shape& edge : dropped) {
        builder.Remove(wire, edge);
      }
      wire.Free(false);
    }
  }
}

// A shell of the body: its faces as the solid holds them, and the narrow
// ones among them.
struct ShellFaces {
  TopoDS_Shape shell;
  std::vector<TopoDS_Shape> faces;
  ShapeMap narrow;
};

// The shell without its narrow faces, the faces around them sewn within
// `tolerance` (local to them); throws when it does not close again, the
// bands' lines (`details`, for the import's trace) after the words.
// `short_edges_out`: without_narrow_faces's.
TopoDS_Shell sewn_without(const ShellFaces& shell, double tolerance, BRepBuilderAPI_Sewing& sewing,
                          const std::string& details, bool short_edges_out) {
  BRep_Builder builder;
  TopoDS_Shell open;
  builder.MakeShell(open);
  for (const TopoDS_Shape& face : shell.faces) {
    if (!shell.narrow.Contains(face)) {
      builder.Add(open, face);
    }
  }
  // The faces that share a vertex with a narrow face: those along its sides
  // and at its ends.
  Ancestors vertex_faces;
  TopExp::MapShapesAndAncestors(open, TopAbs_VERTEX, TopAbs_FACE, vertex_faces);
  ShapeMap around;
  for (int i = 1; i <= shell.narrow.Extent(); ++i) {
    for (TopExp_Explorer it(shell.narrow(i), TopAbs_VERTEX); it.More(); it.Next()) {
      const int found = vertex_faces.FindIndex(it.Current());
      if (found == 0) {
        continue;
      }
      for (const TopoDS_Shape& face : vertex_faces(found)) {
        around.Add(face);
      }
    }
  }
  if (around.IsEmpty()) {
    throw std::runtime_error("the faces narrower than the tolerance have no faces around them\n" + details);
  }
  // The sewing drops every edge no longer than the tolerance from the faces
  // it sews. A face beyond them that shares such an edge with one of them
  // (a short edge elsewhere on a large face around) would keep it, shared by
  // no face any more, and the shell would stay open: that face is sewn too,
  // and so on until no more join (mitcad#5169).
  Ancestors edge_faces;
  TopExp::MapShapesAndAncestors(open, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  ShapeMap seen_edges;
  for (int i = 1; i <= around.Extent(); ++i) {
    for (TopExp_Explorer it(around(i), TopAbs_EDGE); it.More(); it.Next()) {
      if (seen_edges.Contains(it.Current())) {
        continue;
      }
      seen_edges.Add(it.Current());
      if (!dropped_by_sewing(TopoDS::Edge(it.Current()), tolerance)) {
        continue;
      }
      const int found = edge_faces.FindIndex(it.Current());
      if (found == 0) {
        continue;
      }
      for (const TopoDS_Shape& face : edge_faces(found)) {
        around.Add(face);
      }
    }
  }
  // An edge of a face around not longer than the tolerance is taken out of
  // it: the band's end, which only the band shared (not without
  // `short_edges_out`, mitcad#5696).
  const std::vector<DegeneratedPoint> own_degenerated = degenerated_points(open);
  if (short_edges_out) {
    sewing.SetMinTolerance(tolerance);
  }
  sewing.Load(open);
  for (int i = 1; i <= around.Extent(); ++i) {
    sewing.Add(around(i));
  }
  detail::interruptible([&](const Message_ProgressRange& range) { sewing.Perform(range); });
  TopoDS_Shell result;
  int shells = 0;
  for (TopExp_Explorer it(sewing.SewedShape(), TopAbs_SHELL); it.More(); it.Next(), ++shells) {
    result = TopoDS::Shell(it.Current());
  }
  if (shells != 1 || !BRep_Tool::IsClosed(result)) {
    throw std::runtime_error("the body does not close again without its faces narrower than the tolerance\n" + details);
  }
  drop_sewn_degenerated(result, own_degenerated, tolerance);
  result.Closed(true);
  return result;
}

// The volume a closed shell bounds, signed by its faces' orientation.
double signed_volume(const TopoDS_Shape& shell) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shell, props);
  return props.Mass();
}

} // namespace

namespace detail {

std::optional<double> band_width(const TopoDS_Face& face, double limit) {
  const std::optional<Band> band = band_of(face, limit, limit);
  if (!band) {
    return std::nullopt;
  }
  return band->width;
}

ShapePtr without_narrow_faces(const Shape& body, const ShapeMap& narrow, const ShapeMap& on_face, double tolerance,
                              int& taken, const std::string& details, bool short_edges_out) {
  taken = 0;
  std::vector<TopoDS_Shape> solids;
  for (TopExp_Explorer it(body.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    solids.push_back(it.Current());
  }
  // The new body from a copy, so that the sewing writes into no sub-shape
  // of the body.
  const InputCopy copy(body.occt());
  own_pcurves(copy.shape());
  std::vector<occ::handle<BRepBuilderAPI_Sewing>> sewings;
  BRep_Builder builder;
  std::vector<TopoDS_Shape> rebuilt;
  for (const TopoDS_Shape& solid : solids) {
    TopoDS_Solid made;
    builder.MakeSolid(made);
    for (TopoDS_Iterator shells(solid); shells.More(); shells.Next()) {
      const TopoDS_Shape& shell = shells.Value();
      ShellFaces faces;
      faces.shell = copy.of(shell);
      for (TopoDS_Iterator it(shell); it.More(); it.Next()) {
        if (it.Value().ShapeType() != TopAbs_FACE) {
          continue;
        }
        faces.faces.push_back(copy.of(it.Value()));
        if (narrow.Contains(it.Value())) {
          faces.narrow.Add(copy.of(it.Value()));
          ++taken;
          if (on_face.Contains(it.Value())) {
            curves_onto(TopoDS::Face(copy.of(it.Value())), tolerance);
          }
        }
      }
      if (faces.narrow.IsEmpty() || shell.ShapeType() != TopAbs_SHELL) {
        builder.Add(made, faces.shell);
        continue;
      }
      occ::handle<BRepBuilderAPI_Sewing> sewing = new BRepBuilderAPI_Sewing(tolerance);
      TopoDS_Shell sewn = sewn_without(faces, tolerance, *sewing, details, short_edges_out);
      // Facing as the shell did in the solid (a cavity's inwards).
      if ((signed_volume(faces.shell) < 0.0) != (signed_volume(sewn) < 0.0)) {
        sewn.Reverse();
      }
      builder.Add(made, sewn);
      sewings.push_back(sewing);
    }
    rebuilt.push_back(made);
  }
  const TopoDS_Shape result = rebuilt.size() == 1 && body.occt().ShapeType() == TopAbs_SOLID
                                  ? rebuilt.front()
                                  : TopoDS_Shape(compound_of(rebuilt));
  // Names: each face's at its image after the sewing; the narrow faces'
  // are gone.
  FaceNamer namer(result);
  const auto image = [&](const TopoDS_Shape& face) {
    for (const occ::handle<BRepBuilderAPI_Sewing>& sewing : sewings) {
      if (sewing->IsModifiedSubShape(face)) {
        return sewing->ModifiedSubShape(face);
      }
    }
    return face;
  };
  for (int f = 0; f < body.face_count(); ++f) {
    if (narrow.Contains(body.face(f))) {
      continue;
    }
    const TopoDS_Shape face = image(copy.of(body.face(f)));
    if (!namer.contains(face)) {
      continue;
    }
    for (const std::string& name : body.face_names(f)) {
      namer.add(face, name);
    }
  }
  namer.finish();
  return namer.shape();
}

ShapePtr with_taken_pieces_filled(const ShapePtr& result, const std::vector<Shape::NamedFace>& pieces) {
  if (!result || pieces.empty()) {
    return result;
  }
  // (The sides of an edge across a piece lie on the piece's own edges.)
  constexpr double kOnPiece = 1.0e-5;
  const std::array<double, 3> shares = {0.2, 0.5, 0.8};
  // A point of `edge` as `face` runs it: its curve on that face.
  const auto side_point = [](const TopoDS_Edge& edge, const TopoDS_Face& face, double share) -> std::optional<gp_Pnt> {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (curve.IsNull()) {
      return std::nullopt;
    }
    const gp_Pnt2d uv = curve->Value(first + share * (last - first));
    return BRep_Tool::Surface(face)->Value(uv.X(), uv.Y());
  };
  const auto on_piece = [&](const TopoDS_Face& piece, const gp_Pnt& point) {
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), piece);
    return distance.IsDone() && distance.NbSolution() > 0 && distance.Value() <= kOnPiece;
  };
  // `edge` as `face` runs it: an edge of its own along the face's curve of
  // it (its 3D curve built from that one), between the same vertices.
  const auto own_side = [](const TopoDS_Edge& edge, const TopoDS_Face& face) -> TopoDS_Edge {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> on_face = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (on_face.IsNull()) {
      return TopoDS_Edge();
    }
    BRepBuilderAPI_MakeEdge maker(on_face, BRep_Tool::Surface(face), first, last);
    if (!maker.IsDone()) {
      return TopoDS_Edge();
    }
    const TopoDS_Edge spare = maker.Edge();
    if (!BRepLib::BuildCurves3d(spare)) {
      return TopoDS_Edge();
    }
    double from = 0.0;
    double to = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(spare, from, to);
    if (curve.IsNull()) {
      return TopoDS_Edge();
    }
    TopoDS_Vertex v0;
    TopoDS_Vertex v1;
    TopExp::Vertices(TopoDS::Edge(edge.Oriented(TopAbs_FORWARD)), v0, v1);
    BRep_Builder builder;
    TopoDS_Edge side;
    builder.MakeEdge(side, curve, Precision::Confusion());
    builder.Add(side, v0.Oriented(TopAbs_FORWARD));
    builder.Add(side, v1.Oriented(TopAbs_REVERSED));
    builder.Range(side, from, to);
    builder.UpdateEdge(side, on_face, face, Precision::Confusion());
    builder.Range(side, face, first, last);
    return side;
  };
  try {
    OCC_CATCH_SIGNALS
    const TopoDS_Shape& given = result->occt();
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
    TopExp::MapShapesAndUniqueAncestors(given, TopAbs_EDGE, TopAbs_FACE, faces_of);
    BRep_Builder builder;
    // The faces of `result` along a filled edge, each with what replaces
    // that edge in it.
    NCollection_DataMap<TopoDS_Shape, std::size_t, TopTools_ShapeMapHasher> reshape_of;
    std::vector<std::unique_ptr<BRepTools_ReShape>> reshapes;
    std::vector<Shape::NamedFace> fills;
    for (const Shape::NamedFace& named : pieces) {
      const TopoDS_Face piece = TopoDS::Face(named.face);
      Bnd_Box box;
      BRepBndLib::Add(piece, box);
      box.Enlarge(kOnPiece);
      // The edges across the piece: both their sides on it, apart.
      struct Across {
        TopoDS_Edge edge;
        std::array<TopoDS_Face, 2> faces;
      };
      std::vector<Across> across;
      for (int i = 1; i <= faces_of.Extent(); ++i) {
        const TopoDS_Edge& edge = TopoDS::Edge(faces_of.FindKey(i));
        const NCollection_List<TopoDS_Shape>& two = faces_of(i);
        if (two.Extent() != 2 || BRep_Tool::Degenerated(edge)) {
          continue;
        }
        const TopoDS_Face f0 = TopoDS::Face(two.First());
        const TopoDS_Face f1 = TopoDS::Face(two.Last());
        if (f0.IsSame(f1) || BRep_Tool::IsClosed(edge, f0) || BRep_Tool::IsClosed(edge, f1)) {
          continue;
        }
        bool on = true;
        bool apart = false;
        for (const double share : shares) {
          const std::optional<gp_Pnt> p0 = side_point(edge, f0, share);
          const std::optional<gp_Pnt> p1 = side_point(edge, f1, share);
          if (!p0 || !p1 || box.IsOut(*p0) || box.IsOut(*p1) || !on_piece(piece, *p0) || !on_piece(piece, *p1)) {
            on = false;
            break;
          }
          apart = apart || p0->Distance(*p1) > Precision::Confusion();
        }
        if (on && apart) {
          across.push_back({edge, {f0, f1}});
        }
      }
      // Each edge across the piece made two again, each face's own side, and
      // a face on the piece's surface between them, named as the piece.
      TopLoc_Location plane_at;
      const occ::handle<Geom_Surface> plane = BRep_Tool::Surface(piece, plane_at);
      const occ::handle<Geom_Surface> plane_placed = BRep_Tool::Surface(piece);
      for (const Across& a : across) {
        TopoDS_Wire wire;
        builder.MakeWire(wire);
        for (const TopoDS_Face& face : a.faces) {
          const TopoDS_Edge side = own_side(a.edge, face);
          if (side.IsNull()) {
            return result;
          }
          // (The edge as the face holds it, its orientation composed in.)
          TopAbs_Orientation in_face = TopAbs_EXTERNAL;
          for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
            if (x.Current().IsSame(a.edge)) {
              in_face = x.Current().Orientation();
            }
          }
          if (in_face != TopAbs_FORWARD && in_face != TopAbs_REVERSED) {
            return result;
          }
          std::size_t k = 0;
          if (!reshape_of.Find(face, k)) {
            k = reshapes.size();
            reshapes.push_back(std::make_unique<BRepTools_ReShape>());
            reshape_of.Bind(face, k);
          }
          reshapes[k]->Replace(a.edge.Oriented(TopAbs_FORWARD), side.Oriented(TopAbs_FORWARD));
          double from = 0.0;
          double to = 0.0;
          const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(side, from, to);
          double tolerance = Precision::Confusion();
          const occ::handle<Geom2d_Curve> on_plane = GeomProjLib::Curve2d(curve, from, to, plane_placed, tolerance);
          if (curve.IsNull() || on_plane.IsNull()) {
            return result;
          }
          builder.UpdateEdge(side, on_plane, plane, plane_at, Precision::Confusion());
          builder.Range(side, plane, plane_at, from, to);
          // In the new face the other way round, as the face holds it with
          // the piece's orientation composed in.
          const TopAbs_Orientation in_fill = TopAbs::Reverse(in_face);
          builder.Add(wire,
                      side.Oriented(piece.Orientation() == TopAbs_REVERSED ? TopAbs::Reverse(in_fill) : in_fill));
          builder.SameParameter(side, false);
          BRepLib::SameParameter(side, Precision::Confusion());
        }
        TopoDS_Face fill;
        builder.MakeFace(fill, plane, plane_at, Precision::Confusion());
        builder.Add(fill, wire);
        fill.Orientation(piece.Orientation());
        fills.push_back({fill, named.names});
      }
    }
    if (fills.empty()) {
      return result;
    }
    // The body again: each shell with those faces replaced and the fills
    // added to the shell that held them.
    NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher> replaced;
    TopoDS_Compound rebuilt;
    builder.MakeCompound(rebuilt);
    int solids = 0;
    for (TopExp_Explorer s(given, TopAbs_SOLID); s.More(); s.Next()) {
      TopoDS_Solid solid;
      builder.MakeSolid(solid);
      for (TopoDS_Iterator sh(s.Current()); sh.More(); sh.Next()) {
        const TopoDS_Shape& shell = sh.Value();
        TopoDS_Shell made;
        builder.MakeShell(made);
        bool touched = false;
        for (TopoDS_Iterator f(shell); f.More(); f.Next()) {
          std::size_t k = 0;
          if (!reshape_of.Find(f.Value(), k)) {
            builder.Add(made, f.Value());
            continue;
          }
          const TopoDS_Shape face = reshapes[k]->Apply(f.Value().Oriented(TopAbs_FORWARD));
          replaced.Bind(f.Value(), face);
          builder.Add(made, face.Oriented(f.Value().Orientation()));
          touched = true;
        }
        if (touched) {
          // (A fill's orientation is the piece's as the solid holds it.)
          const TopAbs_Orientation shell_in_solid = TopAbs::Compose(s.Current().Orientation(), shell.Orientation());
          for (const Shape::NamedFace& fill : fills) {
            builder.Add(made, shell_in_solid == TopAbs_REVERSED ? fill.face.Reversed() : fill.face);
          }
        }
        made.Orientation(shell.Orientation());
        made.Closed(BRep_Tool::IsClosed(made));
        builder.Add(solid, made);
      }
      solid.Orientation(s.Current().Orientation());
      builder.Add(rebuilt, solid);
      ++solids;
    }
    if (solids != 1 || replaced.IsEmpty()) {
      return result;
    }
    const TopoDS_Shape body = TopoDS_Iterator(rebuilt).Value();
    BRepLib::UpdateTolerances(body, false);
    if (!is_valid(body)) {
      return result;
    }
    for (TopExp_Explorer it(body, TopAbs_SHELL); it.More(); it.Next()) {
      if (!BRep_Tool::IsClosed(it.Current())) {
        return result;
      }
    }
    // The names: the faces' own, a replaced face's at its replacement, the
    // pieces' at their fills.
    std::vector<Shape::NamedFace> names = fills;
    for (int i = 0; i < result->face_count(); ++i) {
      if (result->face_names(i).empty()) {
        continue;
      }
      const TopoDS_Shape* instead = replaced.Seek(result->face(i));
      names.push_back({instead != nullptr ? *instead : TopoDS_Shape(result->face(i)), result->face_names(i)});
    }
    auto made = std::make_shared<Shape>(body, names);
    made->copy_notes(*result);
    return made;
  } catch (const Standard_Failure&) {
    return result;
  }
}

} // namespace detail

SliverCleaning clean_sliver_faces(const Shape& body, double tolerance) {
  detail::require_positive("tolerance", tolerance);
  return detail::run("cleaning faces narrower than the tolerance", [&]() -> SliverCleaning {
    SliverCleaning cleaning;
    // The solids of the body, each with its shells.
    std::vector<TopoDS_Shape> solids;
    for (TopExp_Explorer it(body.occt(), TopAbs_SOLID); it.More(); it.Next()) {
      solids.push_back(it.Current());
    }
    if (solids.empty()) {
      return cleaning;
    }
    // Found on the body itself, which nothing here changes; those measured
    // on their faces among them.
    ShapeMap narrow;
    ShapeMap on_face;
    for (const TopoDS_Shape& solid : solids) {
      // The bands of the solid narrow enough and between other faces; taken
      // out only where the shape check finds the solid invalid at them.
      std::vector<std::pair<TopoDS_Face, Band>> candidates;
      for (TopoDS_Iterator shells(solid); shells.More(); shells.Next()) {
        const TopoDS_Shape& shell = shells.Value();
        if (shell.ShapeType() != TopAbs_SHELL) {
          continue;
        }
        Ancestors edge_faces;
        TopExp::MapShapesAndAncestors(shell, TopAbs_EDGE, TopAbs_FACE, edge_faces);
        int count = 0;
        for (TopExp_Explorer it(shell, TopAbs_FACE); it.More(); it.Next()) {
          ++count;
        }
        for (TopExp_Explorer it(shell, TopAbs_FACE); it.More(); it.Next()) {
          const TopoDS_Face& face = TopoDS::Face(it.Current());
          const std::optional<Band> band = band_of(face, tolerance, kListedWidths * tolerance);
          if (!band) {
            continue;
          }
          // Only a face whose every edge another face of its shell shares.
          bool shared = true;
          for (TopExp_Explorer e(face, TopAbs_EDGE); e.More() && shared; e.Next()) {
            const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
            const int found = edge_faces.FindIndex(edge);
            shared = BRep_Tool::Degenerated(edge) || (found != 0 && edge_faces(found).Extent() >= 2);
          }
          const bool between = shared && count > 3;
          // (Its area at most the tolerance times half its perimeter: a
          // face as wide as the tolerance on average stays, mitcad#5157.)
          const bool thin = band->area <= tolerance * band->length;
          if (band->width <= tolerance && thin && between) {
            candidates.emplace_back(face, *band);
          } else {
            cleaning.details += line("kept", *band,
                                     band->width > tolerance ? " (wider than the tolerance)"
                                     : !thin ? " (its area over the tolerance times half its perimeter)"
                                              : " (not between other faces)");
          }
        }
      }
      if (candidates.empty()) {
        continue;
      }
      // A valid solid stays as it is, its narrow faces with it: they are
      // faces of its own, not slivers that make it invalid.
      const BRepCheck_Analyzer analyzer(solid);
      const bool valid = analyzer.IsValid();
      for (const auto& [face, band] : candidates) {
        const bool taken = !valid && flagged(analyzer, face);
        if (taken) {
          narrow.Add(face);
          if (band.on_face) {
            on_face.Add(face);
          }
          cleaning.details += line("taken out", band, "");
        } else {
          cleaning.details += line("kept", band,
                                   valid ? " (its solid is valid)" : " (the shape check finds nothing wrong with it)");
        }
      }
    }
    if (narrow.IsEmpty()) {
      return cleaning;
    }
    cleaning.body = detail::without_narrow_faces(body, narrow, on_face, tolerance, cleaning.faces, cleaning.details);
    return cleaning;
  });
}

} // namespace mitcad::geometry
