// SPDX-License-Identifier: MIT
#include "mitcad/geometry/body_outline.hpp"

#include <algorithm>
#include <cmath>
#include <optional>
#include <stdexcept>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Geom_Curve.hxx>
#include <HLRAlgo_EdgeIterator.hxx>
#include <HLRAlgo_EdgeStatus.hxx>
#include <HLRAlgo_Projector.hxx>
#include <HLRBRep.hxx>
#include <HLRBRep_Algo.hxx>
#include <HLRBRep_Data.hxx>
#include <HLRBRep_EdgeData.hxx>
#include <IntCurvesFace_ShapeIntersector.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "emboss_projection.hpp"
#include "hlr_short_parts.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "spine.hpp"
#include "thread_break.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kTwoPi = 6.28318530717958647692;

// How far apart (mm) curves may lie and still be one line or conic, and a
// ray from a face that it meets.
constexpr double kTolerance = 1.0e-6;

// How far beside the middle of an edge that ends inside a region (mm) the
// body is looked for: well past the rays' tolerance.
constexpr double kBeside = 1.0e-5;

constexpr const char* kOpen = "the body's outline along the sketch's normal could not be closed";
constexpr const char* kNoArea = "the body covers no area seen along the sketch's normal";

gp_Pnt flat(const gp_Pnt& p) { return gp_Pnt(p.X(), p.Y(), 0.0); }

gp_Vec flat(const gp_Vec& v) { return gp_Vec(v.X(), v.Y(), 0.0); }

std::optional<ModelCurve> line(const gp_Pnt& from, const gp_Pnt& to) {
  if (from.Distance(to) <= Precision::Confusion()) {
    return std::nullopt;
  }
  ModelCurve out;
  out.kind = ModelCurveKind::Line;
  out.start = from;
  out.end = to;
  return out;
}

// A circle or an ellipse seen along Z: center + u cos t + v sin t with u and
// v flattened is an ellipse again, turned to its own axes; seen edge on, the
// line it runs to and fro on.
std::optional<ModelCurve> flat_conic(const ModelCurve& c) {
  const gp_Pnt center = flat(c.center);
  const gp_Vec u = flat(gp_Vec(c.x_axis) * c.major);
  const gp_Vec v = flat(gp_Vec(c.normal.Crossed(c.x_axis)) * c.minor);
  const double turn = 0.5 * std::atan2(2.0 * u.Dot(v), u.SquareMagnitude() - v.SquareMagnitude());
  const gp_Vec a = u * std::cos(turn) + v * std::sin(turn);
  const gp_Vec b = v * std::cos(turn) - u * std::sin(turn);
  double major = a.Magnitude();
  double minor = b.Magnitude();
  if (major <= Precision::Confusion()) {
    return std::nullopt;
  }
  const double first = c.first - turn;
  const double last = c.last - turn;
  if (minor <= Precision::Confusion()) {
    double low = std::min(std::cos(first), std::cos(last));
    double high = std::max(std::cos(first), std::cos(last));
    for (double k = std::ceil(first / (kTwoPi / 2.0)); k * kTwoPi / 2.0 <= last; k += 1.0) {
      const double extreme = std::fmod(std::abs(k), 2.0) < 0.5 ? 1.0 : -1.0;
      low = std::min(low, extreme);
      high = std::max(high, extreme);
    }
    return line(center.Translated(a * low), center.Translated(a * high));
  }
  if ((last - first) * major <= Precision::Confusion()) {
    return std::nullopt;
  }
  if (std::abs(major - minor) <= 1.0e-9) {
    major = minor = 0.5 * (major + minor);
  }
  ModelCurve out;
  out.kind = ModelCurveKind::Conic;
  out.center = center;
  out.normal = gp_Dir(0.0, 0.0, a.Crossed(b).Z() > 0.0 ? 1.0 : -1.0);
  out.x_axis = gp_Dir(a);
  out.major = major;
  out.minor = minor;
  out.first = first;
  out.last = last;
  out.closed = c.closed;
  return out;
}

// How far the curve goes along the direction from `from`, the most that
// `sign` times that distance gets: at an end, or where it turns round
// between.
double reach(const BRepAdaptor_Curve& curve, int spans, const gp_Pnt& from, const gp_Vec& along, double sign) {
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  const auto at = [&](double t) { return sign * gp_Vec(from, curve.Value(t)).Dot(along); };
  const int steps = 16 * std::max(1, spans);
  const auto parameter = [&](int i) { return first + (last - first) * i / steps; };
  int best = 0;
  for (int i = 1; i <= steps; ++i) {
    if (at(parameter(i)) > at(parameter(best))) {
      best = i;
    }
  }
  double low = parameter(std::max(0, best - 1));
  double high = parameter(std::min(steps, best + 1));
  for (int i = 0; i < 80; ++i) {
    const double left = low + (high - low) / 3.0;
    const double right = high - (high - low) / 3.0;
    (at(left) < at(right) ? low : high) = at(left) < at(right) ? left : right;
  }
  return sign * std::max(at(parameter(best)), at(0.5 * (low + high)));
}

// A B-spline seen along Z: its poles flattened, which is exact; one that
// runs along a line (a profile seen edge on) is the line it covers.
std::optional<ModelCurve> flat_spline(const ModelCurve& c) {
  ModelCurve out = c;
  for (gp_Pnt& pole : out.poles) {
    pole = flat(pole);
  }
  gp_Pnt far = out.poles.front();
  for (const gp_Pnt& pole : out.poles) {
    if (pole.Distance(out.poles.front()) > far.Distance(out.poles.front())) {
      far = pole;
    }
  }
  if (far.Distance(out.poles.front()) <= Precision::Confusion()) {
    return std::nullopt;
  }
  const gp_Vec along(gp_Dir(gp_Vec(out.poles.front(), far)));
  const gp_Lin axis(out.poles.front(), gp_Dir(along));
  if (std::any_of(out.poles.begin(), out.poles.end(),
                  [&axis](const gp_Pnt& pole) { return axis.Distance(pole) > kTolerance; })) {
    return recognised_curve(out);
  }
  const gp_Pnt from = out.poles.front();
  const BRepAdaptor_Curve curve(detail::model_edge(out));
  const int spans = static_cast<int>(out.poles.size());
  return line(from.Translated(along * reach(curve, spans, from, along, -1.0)),
              from.Translated(along * reach(curve, spans, from, along, 1.0)));
}

std::optional<ModelCurve> flattened(const ModelCurve& c) {
  switch (c.kind) {
  case ModelCurveKind::Line:
    return line(flat(c.start), flat(c.end));
  case ModelCurveKind::Conic: {
    const std::optional<ModelCurve> conic = flat_conic(c);
    return conic ? recognised_curve(*conic) : conic;
  }
  case ModelCurveKind::BSpline:
    return flat_spline(c);
  case ModelCurveKind::Point:
  case ModelCurveKind::Helix:
    break;
  }
  return std::nullopt;
}

// The body's edges and the outlines of its curved faces that are seen along
// Z, in the plane Z = 0. Every point on the boundary of what the body covers
// is on one of them; those inside only divide it. The parts are taken from
// the hidden-line algorithm in space and flattened here: the lines it draws
// itself are chords for a round edge seen edge on, a parabola or a hyperbola.
NCollection_List<TopoDS_Shape> seen_edges(const TopoDS_Shape& body) {
  const occ::handle<HLRBRep_Algo> algo = new HLRBRep_Algo();
  algo->Add(body);
  algo->Projector(HLRAlgo_Projector(gp::XOY()));
  {
    const detail::BreakOnThisThread stops;
    algo->Update();
    throw_if_cancelled();
    algo->Hide();
    throw_if_cancelled();
  }
  detail::join_short_parts(*algo);
  const occ::handle<HLRBRep_Data> data = algo->DataStructure();
  if (data.IsNull()) {
    throw std::runtime_error(kOpen);
  }
  NCollection_List<TopoDS_Shape> edges;
  const auto add = [&edges](const TopoDS_Edge& part) {
    if (part.IsNull() || BRep_Tool::Degenerated(part)) {
      return;
    }
    if (const std::optional<ModelCurve> curve = flattened(edge_curve(TopoDS::Edge(part.Oriented(TopAbs_FORWARD))))) {
      edges.Append(detail::model_edge(*curve));
    }
  };
  for (int e = 1; e <= data->NbEdges(); ++e) {
    throw_if_cancelled();
    HLRBRep_EdgeData& edge = data->EDataArray().ChangeValue(e);
    HLRAlgo_EdgeStatus& status = edge.Status();
    if (edge.Vertical() || status.AllHidden()) {
      continue;
    }
    if (status.AllVisible()) {
      add(TopoDS::Edge(data->EdgeMap()(e)));
      continue;
    }
    HLRAlgo_EdgeIterator it;
    for (it.InitVisible(status); it.MoreVisible(); it.NextVisible()) {
      double first = 0.0;
      double last = 0.0;
      float first_tolerance = 0.0F;
      float last_tolerance = 0.0F;
      it.Visible(first, first_tolerance, last, last_tolerance);
      add(HLRBRep::MakeEdge3d(edge.Geometry(), first, last));
    }
  }
  return edges;
}

// Where lines along Z meet the body.
class Cover {
public:
  Cover(const TopoDS_Shape& body, double low, double high) : m_low(low), m_high(high) { m_rays.Load(body, kTolerance); }

  // Also where the line meets it on an edge or a seam: a point inside a
  // region is on no outline.
  bool at(const gp_Pnt& p) {
    m_rays.Perform(gp_Lin(flat(p), gp::DZ()), m_low, m_high);
    if (!m_rays.IsDone()) {
      throw std::runtime_error(kOpen);
    }
    return m_rays.NbPnt() > 0;
  }

private:
  IntCurvesFace_ShapeIntersector m_rays;
  double m_low;
  double m_high;
};

// An edge that ends inside a region does not bound it. The region beside it
// must be what the region was found to be: else a part of the outline is
// missing, and the region holds covered and open places.
void require_same_beside(const TopoDS_Edge& edge, bool covered, Cover& cover) {
  const BRepAdaptor_Curve curve(edge);
  gp_Pnt middle;
  gp_Vec along;
  curve.D1(0.5 * (curve.FirstParameter() + curve.LastParameter()), middle, along);
  if (along.Magnitude() <= gp::Resolution()) {
    return;
  }
  const gp_Vec beside = gp_Vec(gp::DZ()).Crossed(along.Normalized()) * kBeside;
  if (cover.at(middle.Translated(beside)) != covered || cover.at(middle.Translated(-beside)) != covered) {
    throw std::runtime_error(kOpen);
  }
}

using EdgeUses = NCollection_IndexedDataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher>;

// The edges that the region is bounded by on one side, counted in `uses`.
void count_edges(const TopoDS_Face& region, bool covered, Cover& cover, EdgeUses& uses) {
  EdgeUses own;
  for (TopExp_Explorer it(region, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Shape& edge = it.Current();
    const bool bounds = edge.Orientation() == TopAbs_FORWARD || edge.Orientation() == TopAbs_REVERSED;
    const int sides = bounds ? 1 : 2;
    if (int* known = own.ChangeSeek(edge)) {
      *known += sides;
    } else {
      own.Add(edge, sides);
    }
  }
  for (int i = 1; i <= own.Extent(); ++i) {
    if (own.FindFromIndex(i) > 1) {
      require_same_beside(TopoDS::Edge(own.FindKey(i)), covered, cover);
    } else if (int* known = uses.ChangeSeek(own.FindKey(i))) {
      ++*known;
    } else {
      uses.Add(own.FindKey(i), 1);
    }
  }
}

// One curve of the outline, between two vertices (the same for a closed
// one). A curve that is no line or conic keeps the one it is a part of.
struct Piece {
  ModelCurve curve;
  occ::handle<Geom_Curve> whole;
  double first = 0.0;
  double last = 0.0;
  int from = 0;
  int to = 0;
  std::vector<gp_Pnt> joints; // on a line, where its pieces met
  bool taken = false;
};

bool joined_line(Piece& p, const Piece& q, bool at_end, bool from_start, const gp_Pnt& at) {
  const gp_Pnt a = at_end ? p.curve.start : p.curve.end;
  const gp_Pnt b = from_start ? q.curve.end : q.curve.start;
  const double length = a.Distance(b);
  if (length <= Precision::Confusion()) {
    return false;
  }
  std::vector<gp_Pnt> joints = p.joints;
  joints.insert(joints.end(), q.joints.begin(), q.joints.end());
  joints.push_back(at);
  const gp_Lin whole(a, gp_Dir(gp_Vec(a, b)));
  for (const gp_Pnt& joint : joints) {
    const double along = gp_Vec(a, joint).Dot(gp_Vec(whole.Direction()));
    if (whole.Distance(joint) > kTolerance || along <= 0.0 || along >= length) {
      return false;
    }
  }
  p.curve.start = a;
  p.curve.end = b;
  p.joints = std::move(joints);
  return true;
}

bool joined_conic(Piece& p, const Piece& q, bool at_end) {
  const ModelCurve& c = p.curve;
  const ModelCurve& d = q.curve;
  if (c.closed || d.closed || c.center.Distance(d.center) > kTolerance || std::abs(c.major - d.major) > kTolerance ||
      std::abs(c.minor - d.minor) > kTolerance) {
    return false;
  }
  if (std::abs(c.major - c.minor) > kTolerance &&
      gp_Vec(c.x_axis).CrossMagnitude(gp_Vec(d.x_axis)) * c.major > kTolerance) {
    return false;
  }
  const double sweep = d.last - d.first;
  if (at_end) {
    p.curve.last += sweep;
  } else {
    p.curve.first -= sweep;
  }
  return true;
}

bool joined_part(Piece& p, const Piece& q, bool at_end, bool from_start) {
  const double end = at_end ? p.last : p.first;
  const double start = from_start ? q.first : q.last;
  if (p.whole != q.whole || at_end != from_start || std::abs(end - start) > 1.0e-9 * std::max(1.0, std::abs(end))) {
    return false;
  }
  (at_end ? p.last : p.first) = from_start ? q.last : q.first;
  return true;
}

// `q` joined to `p` at the vertex both end at, when they run on one curve.
bool joined(Piece& p, const Piece& q, int vertex, const gp_Pnt& at) {
  if (p.curve.kind != q.curve.kind) {
    return false;
  }
  const bool at_end = p.to == vertex;
  const bool from_start = q.from == vertex;
  const bool done = p.curve.kind == ModelCurveKind::Line    ? joined_line(p, q, at_end, from_start, at)
                    : p.curve.kind == ModelCurveKind::Conic ? joined_conic(p, q, at_end)
                                                            : joined_part(p, q, at_end, from_start);
  if (!done) {
    return false;
  }
  const int other = p.from == vertex ? p.to : p.from;
  const int next = from_start ? q.to : q.from;
  if (p.curve.kind == ModelCurveKind::Line) {
    p.from = other;
    p.to = next;
  } else {
    (at_end ? p.to : p.from) = next;
  }
  if (p.curve.kind == ModelCurveKind::Conic && p.from == p.to) {
    p.curve.closed = true;
    p.curve.last = p.curve.first + kTwoPi;
  }
  return true;
}

// The boundary's edges as curves, those that other edges only divided whole
// again.
std::vector<ModelCurve> whole_curves(const std::vector<TopoDS_Edge>& edges) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  std::vector<Piece> pieces;
  for (const TopoDS_Edge& edge : edges) {
    const TopoDS_Edge forward = TopoDS::Edge(edge.Oriented(TopAbs_FORWARD));
    Piece piece;
    piece.curve = edge_curve(forward);
    piece.whole = BRep_Tool::Curve(forward, piece.first, piece.last);
    TopoDS_Vertex from;
    TopoDS_Vertex to;
    TopExp::Vertices(forward, from, to);
    if (from.IsNull() || to.IsNull()) {
      throw std::runtime_error(kOpen);
    }
    piece.from = vertices.Add(from);
    piece.to = vertices.Add(to);
    pieces.push_back(std::move(piece));
  }
  std::vector<std::vector<std::size_t>> ending(static_cast<std::size_t>(vertices.Extent()) + 1);
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    ending[static_cast<std::size_t>(pieces[i].from)].push_back(i);
    ending[static_cast<std::size_t>(pieces[i].to)].push_back(i);
  }
  for (int v = 1; v <= vertices.Extent(); ++v) {
    const std::vector<std::size_t>& here = ending[static_cast<std::size_t>(v)];
    // Each loop passes a vertex once; where two loops touch, both keep it.
    if (here.size() != 2 || here[0] == here[1]) {
      continue;
    }
    const std::size_t kept = here[0];
    const std::size_t gone = here[1];
    if (!joined(pieces[kept], pieces[gone], v, BRep_Tool::Pnt(TopoDS::Vertex(vertices.FindKey(v))))) {
      continue;
    }
    pieces[gone].taken = true;
    const int next = pieces[gone].from == v ? pieces[gone].to : pieces[gone].from;
    std::vector<std::size_t>& there = ending[static_cast<std::size_t>(next)];
    std::replace(there.begin(), there.end(), gone, kept);
  }
  std::vector<ModelCurve> curves;
  for (const Piece& piece : pieces) {
    if (piece.taken) {
      continue;
    }
    if (piece.curve.kind != ModelCurveKind::BSpline) {
      curves.push_back(piece.curve);
      continue;
    }
    BRepBuilderAPI_MakeEdge maker(piece.whole, piece.first, piece.last);
    if (!maker.IsDone()) {
      throw std::runtime_error(kOpen);
    }
    curves.push_back(edge_curve(maker.Edge()));
  }
  return curves;
}

ModelCurve placed(ModelCurve curve, const gp_Trsf& to_body) {
  for (gp_Pnt* point : {&curve.start, &curve.end, &curve.center}) {
    point->Transform(to_body);
  }
  curve.normal.Transform(to_body);
  curve.x_axis.Transform(to_body);
  for (gp_Pnt& pole : curve.poles) {
    pole.Transform(to_body);
  }
  return curve;
}

// The body's solids, or a surface body as it is.
TopoDS_Shape material_of(const TopoDS_Shape& body) {
  TopExp_Explorer solids(body, TopAbs_SOLID);
  if (!solids.More()) {
    if (!TopExp_Explorer(body, TopAbs_FACE).More()) {
      throw std::invalid_argument(kNoArea);
    }
    return body;
  }
  BRep_Builder builder;
  TopoDS_Compound material;
  builder.MakeCompound(material);
  for (; solids.More(); solids.Next()) {
    builder.Add(material, solids.Current());
  }
  return material;
}

} // namespace

std::vector<ModelCurve> body_outline(const Shape& body, const gp_Dir& direction) {
  return detail::run("body outline", [&] {
    detail::require_surfaces(body.occt(), "body outline");
    const TopoDS_Shape material = material_of(body.occt());
    Bnd_Box around;
    BRepBndLib::Add(material, around);
    if (around.IsVoid() || around.IsOpen()) {
      throw std::runtime_error(kNoArea);
    }
    const gp_Pnt middle(around.CornerMin().XYZ().Added(around.CornerMax().XYZ()).Multiplied(0.5));

    // The direction along Z and the body's middle in the origin, on a copy:
    // the hidden-line algorithm may change what it reads.
    gp_Trsf to_view;
    to_view.SetTransformation(gp_Ax3(middle, direction));
    const TopoDS_Shape local = BRepBuilderAPI_Copy(material, true, false).Shape().Moved(TopLoc_Location(to_view));
    Bnd_Box bounds;
    BRepBndLib::Add(local, bounds);
    const gp_Pnt low = bounds.CornerMin();
    const gp_Pnt high = bounds.CornerMax();
    const double margin = std::max(1.0, low.Distance(high) * 0.01);

    const NCollection_List<TopoDS_Shape> seen = seen_edges(local);
    if (seen.IsEmpty()) {
      throw std::runtime_error(kNoArea);
    }
    // The plane round the body, divided along them: each region is covered
    // by the body as a whole or not at all.
    const TopoDS_Face domain = BRepBuilderAPI_MakeFace(gp_Pln(gp::XOY()), low.X() - margin, high.X() + margin,
                                                       low.Y() - margin, high.Y() + margin)
                                   .Face();
    NCollection_List<TopoDS_Shape> divided;
    divided.Append(domain);
    BRepAlgoAPI_Splitter splitter;
    splitter.SetArguments(divided);
    splitter.SetTools(seen);
    splitter.SetNonDestructive(true);
    detail::build(splitter);
    if (!splitter.IsDone() || splitter.HasErrors() || splitter.Shape().IsNull()) {
      throw std::runtime_error(kOpen);
    }
    Cover cover(local, low.Z() - margin, high.Z() + margin);
    // The regions' edges by how many covered regions they bound: those of
    // one bound what the body covers, those of two only divide it.
    EdgeUses uses;
    EdgeUses open;
    for (TopExp_Explorer it(splitter.Shape(), TopAbs_FACE); it.More(); it.Next()) {
      throw_if_cancelled();
      const TopoDS_Face region = TopoDS::Face(it.Current());
      gp_Pnt inside;
      gp_Vec normal;
      if (!detail::inner_point(region, inside, normal)) {
        throw std::runtime_error(kOpen);
      }
      const bool covered = cover.at(inside);
      count_edges(region, covered, cover, covered ? uses : open);
    }
    std::vector<TopoDS_Edge> boundary;
    for (int i = 1; i <= uses.Extent(); ++i) {
      if (uses.FindFromIndex(i) != 1) {
        continue;
      }
      // On its other side is a region that is not covered. The rim of the
      // plane round the body has none: a covered region out to there is one
      // whose outline is open.
      if (!open.Contains(uses.FindKey(i))) {
        throw std::runtime_error(kOpen);
      }
      boundary.push_back(TopoDS::Edge(uses.FindKey(i)));
    }
    if (boundary.empty()) {
      throw std::runtime_error(kNoArea);
    }
    std::vector<ModelCurve> curves = whole_curves(boundary);
    const gp_Trsf to_body = to_view.Inverted();
    for (ModelCurve& curve : curves) {
      curve = placed(std::move(curve), to_body);
    }
    return curves;
  });
}

} // namespace mitcad::geometry
