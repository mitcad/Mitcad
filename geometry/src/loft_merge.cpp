// SPDX-License-Identifier: MIT
#include "loft_merge.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>
#include <optional>
#include <stdexcept>

#include <Adaptor3d_Curve.hxx>
#include <Approx_CurvilinearParameter.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepGProp.hxx>
#include <BRepLib_FindSurface.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomConvert_CompCurveToBSplineCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

namespace mitcad::geometry::detail {
namespace {

// A section's edges in order round its wire, each as the wire runs it, and
// their names.
struct Loop {
  std::vector<TopoDS_Edge> edges;
  std::vector<std::optional<std::string>> names;
  bool closed = false;
};

Loop loop_of(const NamedWire& named) {
  Loop loop;
  for (BRepTools_WireExplorer it(named.wire); it.More(); it.Next()) {
    const TopoDS_Edge& edge = it.Current();
    loop.edges.push_back(edge);
    std::optional<std::string> name;
    for (const auto& [e, n] : named.edges) {
      if (e.IsSame(edge)) {
        name = n;
        break;
      }
    }
    loop.names.push_back(name);
  }
  loop.closed = !loop.edges.empty() && BRep_Tool::IsClosed(named.wire);
  return loop;
}

bool reversed(const TopoDS_Edge& edge) { return edge.Orientation() == TopAbs_REVERSED; }

// The point and the derivative where the edge starts (`start`) or ends as
// its wire runs it.
std::pair<gp_Pnt, gp_Vec> end_of(const TopoDS_Edge& edge, bool start) {
  const BRepAdaptor_Curve curve(edge);
  const double u = start != reversed(edge) ? curve.FirstParameter() : curve.LastParameter();
  gp_Pnt p;
  gp_Vec d;
  curve.D1(u, p, d);
  if (reversed(edge)) {
    d.Reverse();
  }
  return {p, d};
}

// Edge a runs on into edge b without a corner.
bool tangent_join(const TopoDS_Edge& a, const TopoDS_Edge& b) {
  if (BRep_Tool::Degenerated(a) || BRep_Tool::Degenerated(b)) {
    return false;
  }
  const gp_Vec out = end_of(a, false).second;
  const gp_Vec in = end_of(b, true).second;
  if (out.Magnitude() <= 1.0e-12 || in.Magnitude() <= 1.0e-12) {
    return false;
  }
  return out.Angle(in) <= kTangentJoinAngle;
}

// Consecutive edges of a section meet within this distance (mm).
constexpr double kJoinGap = 1.0e-6;

// What a loft's refusal to join a section's edges names.
const char* const kLoftSection = "the tangent edges of a loft section";

// The edge as its wire runs it, by arc length from 0: a polynomial
// B-spline within kJoinTolerance of it, continuous in its second
// derivative (an edge is smooth along itself), leaving and arriving with
// the edge's unit tangent at its ends (the approximation keeps the
// derivatives at the ends of its range). The approximation runs over
// [0, 1], at the edge's length as its speed: its knots are scaled to
// [0, length], so that every piece runs at unit speed and the joins'
// derivatives are the edges' unit tangents (mitcad#2271: left over
// [0, 1], a join's mean of a long line's and a short arc's derivatives
// bent both by half a millimetre).
occ::handle<Geom_BSplineCurve> by_length(const TopoDS_Edge& edge, const std::string& subject) {
  const occ::handle<Adaptor3d_Curve> along = new BRepAdaptor_Curve(edge);
  const double length = GCPnts_AbscissaPoint::Length(*along);
  if (!(length > Precision::Confusion())) {
    throw std::runtime_error(subject + " could not be joined into one curve");
  }
  const Approx_CurvilinearParameter approximation(along, kJoinTolerance, GeomAbs_C2, 9, 1000);
  if (!approximation.HasResult() || approximation.MaxError3d() > 10 * kJoinTolerance) {
    throw std::runtime_error(subject + " could not be joined into one curve");
  }
  occ::handle<Geom_BSplineCurve> curve = approximation.Curve3d();
  if (reversed(edge)) {
    curve->Reverse();
  }
  NCollection_Array1<double> knots(curve->Knots());
  const double first = knots(knots.Lower());
  const double last = knots(knots.Upper());
  for (int i = knots.Lower(); i <= knots.Upper(); ++i) {
    knots(i) = (knots(i) - first) / (last - first) * length;
  }
  curve->SetKnots(knots);
  return curve;
}

// The clamped curve's first derivative where it starts (`start`) or ends
// set to `d`: the pole next to that end moved along, the rest as they
// were (the derivative there is that pole's offset from the end pole over
// a factor of the knots).
void set_end_derivative(Geom_BSplineCurve& curve, bool start, const gp_Vec& d) {
  const int poles = curve.NbPoles();
  if (poles < 4) {
    return;
  }
  const int end = start ? 1 : poles;
  const int next = start ? 2 : poles - 1;
  const gp_Vec now = curve.DN(start ? curve.FirstParameter() : curve.LastParameter(), 1);
  if (now.Magnitude() <= 1.0e-12) {
    return;
  }
  const double factor = curve.Pole(end).Distance(curve.Pole(next)) / now.Magnitude();
  const gp_Vec move = (start ? d - now : now - d) * factor;
  curve.SetPole(next, curve.Pole(next).Translated(move));
}

// The edges, as they run one after another (a closed ring when `closed`),
// as one curve by arc length: a polynomial B-spline within kJoinTolerance
// of them (mitcad#2162), continuous in its second derivative along each
// edge and in its first across their joins and where a ring closes, each
// join leaving and arriving with the mean of the two edges' unit tangents
// there (mitcad#2271: approximated whole at C1, every knot of the curve
// was only C1, and an offset of the lofted surface creased at each one).
occ::handle<Geom_BSplineCurve> joined_curve(const std::vector<TopoDS_Edge>& edges, bool closed,
                                             const std::string& subject = kLoftSection) {
  std::vector<occ::handle<Geom_BSplineCurve>> pieces;
  int degree = 1;
  for (const TopoDS_Edge& edge : edges) {
    pieces.push_back(by_length(edge, subject));
    degree = std::max(degree, pieces.back()->Degree());
  }
  for (const occ::handle<Geom_BSplineCurve>& piece : pieces) {
    if (piece->Degree() < degree) {
      piece->IncreaseDegree(degree);
    }
  }
  const std::size_t n = pieces.size();
  for (std::size_t k = 0; k < n; ++k) {
    if (k + 1 == n && !closed) {
      break;
    }
    const occ::handle<Geom_BSplineCurve>& before = pieces[k];
    const occ::handle<Geom_BSplineCurve>& after = pieces[(k + 1) % n];
    const gp_Vec mean =
        (before->DN(before->LastParameter(), 1) + after->DN(after->FirstParameter(), 1)) / 2.0;
    set_end_derivative(*before, false, mean);
    set_end_derivative(*after, true, mean);
  }
  // Each piece after the one before, by arc length on from its end, the
  // knot between them once less than the degree (both have the same
  // derivative there).
  GeomConvert_CompCurveToBSplineCurve joining(pieces.front());
  for (std::size_t k = 1; k < n; ++k) {
    if (!joining.Add(pieces[k], kJoinGap, true, false, degree - 1)) {
      throw std::runtime_error(subject + " could not be joined in order");
    }
  }
  occ::handle<Geom_BSplineCurve> curve = joining.BSplineCurve();
  if (curve->Continuity() < GeomAbs_C1) {
    throw std::runtime_error(subject + " could not be joined into one smooth curve");
  }
  const gp_Pnt start = end_of(edges.front(), true).first;
  const gp_Pnt end = end_of(edges.back(), false).first;
  if (curve->StartPoint().Distance(start) > kJoinGap || curve->EndPoint().Distance(end) > kJoinGap) {
    throw std::runtime_error(subject + " could not be joined in order");
  }
  if (closed) {
    // The ring closes exactly where it starts.
    curve->SetPole(curve->NbPoles(), curve->Pole(1));
  }
  return curve;
}

TopoDS_Edge edge_between(const occ::handle<Geom_BSplineCurve>& curve, const TopoDS_Vertex& from,
                         const TopoDS_Vertex& to) {
  BRepBuilderAPI_MakeEdge edge(curve, from, to, curve->FirstParameter(), curve->LastParameter());
  if (!edge.IsDone()) {
    throw std::runtime_error("the tangent edges of a loft section could not be joined into one edge");
  }
  return edge.Edge();
}

// Where a section lies: the centre of its edges, the normal of its plane
// (none when it is not planar) and the point it starts at.
struct Placement {
  gp_Pnt centre;
  std::optional<gp_Dir> normal;
  gp_Pnt seam;
};

Placement placement_of(const TopoDS_Wire& wire, const std::vector<TopoDS_Edge>& edges) {
  Placement placed;
  GProp_GProps props;
  BRepGProp::LinearProperties(wire, props);
  placed.centre = props.CentreOfMass();
  BRepLib_FindSurface finder(wire, -1, true);
  if (finder.Found()) {
    occ::handle<Geom_Surface> surface = finder.Surface();
    if (!finder.Location().IsIdentity()) {
      surface = occ::down_cast<Geom_Surface>(surface->Transformed(finder.Location().Transformation()));
    }
    if (const occ::handle<Geom_Plane> plane = occ::down_cast<Geom_Plane>(surface); !plane.IsNull()) {
      placed.normal = plane->Pln().Axis().Direction();
    }
  }
  placed.seam = end_of(edges.front(), true).first;
  return placed;
}

// +1 when the edges run counter-clockwise round the normal about the centre.
double sense(const std::vector<TopoDS_Edge>& edges, const gp_Pnt& centre, const gp_Dir& normal) {
  double area = 0.0;
  bool started = false;
  gp_Vec first;
  gp_Vec previous;
  for (const TopoDS_Edge& edge : edges) {
    const BRepAdaptor_Curve curve(edge);
    const double a = curve.FirstParameter();
    const double b = curve.LastParameter();
    for (int k = 0; k < 16; ++k) {
      const double t = reversed(edge) ? b - (b - a) * k / 16 : a + (b - a) * k / 16;
      const gp_Vec p(centre, curve.Value(t));
      if (started) {
        area += previous.Crossed(p).Dot(gp_Vec(normal));
      } else {
        first = p;
        started = true;
      }
      previous = p;
    }
  }
  area += previous.Crossed(first).Dot(gp_Vec(normal));
  return area >= 0.0 ? 1.0 : -1.0;
}

// The ring the other way round.
std::vector<TopoDS_Edge> turned(const std::vector<TopoDS_Edge>& ring) {
  std::vector<TopoDS_Edge> other;
  for (std::size_t j = ring.size(); j-- > 0;) {
    other.push_back(TopoDS::Edge(ring[j].Reversed()));
  }
  return other;
}

// A plane's normal clearly along the way from one section to the next
// (mitcad#3051): the cosine of their angle at least this.
constexpr double kAlongTravel = 0.1;

// Whether the next section's plane normal `next` (at `to`) points the other
// way than the section's before it, `before` (at `from`), so that it is to
// be reversed. Where both normals run clearly along the way from the one
// section to the other, the same way along it, as the loft is to run
// through both (mitcad#3051): two circles on perpendicular planes, whose
// normals are square to each other and so tell no way by themselves, then
// pair their points as the turn round the corner between them carries them,
// never mirrored into a twist (as OCCT's matching of sections' wires turns
// them). Otherwise, as sections side by side, the normals the same way.
bool opposed(const gp_Dir& before, const gp_Dir& next, const gp_Pnt& from, const gp_Pnt& to) {
  const gp_Vec travel(from, to);
  if (travel.Magnitude() > Precision::Confusion()) {
    const gp_Dir along(travel);
    const double a = before.Dot(along);
    const double b = next.Dot(along);
    if (std::abs(a) >= kAlongTravel && std::abs(b) >= kAlongTravel) {
      return (a > 0.0) != (b > 0.0);
    }
  }
  return next.Dot(before) < 0.0;
}

// The vector `v` (in the plane of normal `from`) carried into the plane of
// normal `to`: turned as the one normal turns into the other, then laid in
// that plane.
gp_Vec carried(const gp_Vec& v, const gp_Dir& from, const gp_Dir& to) {
  gp_Vec result = v;
  const gp_Vec axis = gp_Vec(from).Crossed(gp_Vec(to));
  if (axis.Magnitude() > 1.0e-12) {
    result.Rotate(gp_Ax1(gp::Origin(), gp_Dir(axis)), from.Angle(to));
  }
  return result - gp_Vec(to) * result.Dot(gp_Vec(to));
}

// Where the ray from the centre along `towards` (in the ring's plane of
// `normal`) crosses the ring: the edge and its curve's parameter, the
// crossing nearest to `target` where it crosses more than once.
std::optional<std::pair<std::size_t, double>> crossing(const std::vector<TopoDS_Edge>& ring, const gp_Pnt& centre,
                                                       const gp_Dir& normal, const gp_Vec& towards,
                                                       const gp_Pnt& target) {
  if (towards.Magnitude() <= 1.0e-9) {
    return std::nullopt;
  }
  const gp_Vec along(gp_Dir(towards).XYZ());
  const gp_Vec across = gp_Vec(normal).Crossed(along);
  std::optional<std::pair<std::size_t, double>> best;
  double nearest = 0.0;
  for (std::size_t k = 0; k < ring.size(); ++k) {
    const BRepAdaptor_Curve curve(ring[k]);
    const double a = curve.FirstParameter();
    const double b = curve.LastParameter();
    const auto side = [&](double u) { return gp_Vec(centre, curve.Value(u)).Dot(across); };
    constexpr int kSamples = 64;
    double u0 = a;
    double s0 = side(a);
    for (int j = 1; j <= kSamples; ++j) {
      const double u1 = a + (b - a) * j / kSamples;
      const double s1 = side(u1);
      if ((s0 <= 0.0) != (s1 <= 0.0) || s0 == 0.0) {
        double lo = u0;
        double hi = u1;
        const bool low_negative = s0 <= 0.0;
        for (int i = 0; i < 80; ++i) {
          const double mid = (lo + hi) / 2;
          if ((side(mid) <= 0.0) == low_negative) {
            lo = mid;
          } else {
            hi = mid;
          }
        }
        const double u = s0 == 0.0 ? u0 : (lo + hi) / 2;
        const gp_Pnt p = curve.Value(u);
        if (gp_Vec(centre, p).Dot(along) > 0.0) {
          const double distance = p.Distance(target);
          if (!best || distance < nearest) {
            best = std::pair{k, u};
            nearest = distance;
          }
        }
      }
      u0 = u1;
      s0 = s1;
    }
  }
  return best;
}

// A cut this close to an end of its edge (mm) is made at that end: the
// piece between would be a sliver of the joined curve.
constexpr double kShortestPiece = 1.0e-4;

// The ring from the point at parameter u of its edge k round to that point
// again, the edge cut there (not cut at its ends).
std::vector<TopoDS_Edge> from_point(const std::vector<TopoDS_Edge>& ring, std::size_t k, double u) {
  const std::size_t n = ring.size();
  const TopoDS_Edge& edge = ring[k];
  double f = 0.0;
  double l = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, f, l);
  const double slack = 1.0e-9 * std::max(1.0, std::abs(l - f));
  const double start = reversed(edge) ? l : f;
  const double end = reversed(edge) ? f : l;
  std::vector<TopoDS_Edge> out;
  const auto rotated = [&](std::size_t from) {
    for (std::size_t j = 0; j < n; ++j) {
      out.push_back(ring[(from + j) % n]);
    }
    return out;
  };
  const auto close_to = [&](double end_parameter) {
    return std::abs(u - end_parameter) <= slack ||
           curve->Value(u).Distance(curve->Value(end_parameter)) <= kShortestPiece;
  };
  if (curve.IsNull() || close_to(start)) {
    return rotated(k);
  }
  if (close_to(end)) {
    return rotated((k + 1) % n);
  }
  const TopoDS_Vertex at = BRepBuilderAPI_MakeVertex(curve->Value(u)).Vertex();
  const TopoDS_Vertex at_f = TopExp::FirstVertex(edge);
  const TopoDS_Vertex at_l = TopExp::LastVertex(edge);
  BRepBuilderAPI_MakeEdge low(curve, at_f, at, f, u);
  BRepBuilderAPI_MakeEdge high(curve, at, at_l, u, l);
  if (!low.IsDone() || !high.IsDone()) {
    return rotated(k);
  }
  // From the cut on as the ring runs, round to the cut again.
  out.push_back(reversed(edge) ? TopoDS::Edge(low.Edge().Reversed()) : high.Edge());
  for (std::size_t j = 1; j < n; ++j) {
    out.push_back(ring[(k + j) % n]);
  }
  out.push_back(reversed(edge) ? TopoDS::Edge(high.Edge().Reversed()) : low.Edge());
  return out;
}

// A section in the work: its loop, and for one smooth all round the ring
// to join (turned and started where it is to start).
struct Work {
  Loop loop;
  bool smooth = false;
  std::vector<TopoDS_Edge> ring;
  Placement placed;
  std::optional<gp_Dir> normal; // its plane's normal, the same way as its neighbours'
  double turn = 1.0;
};

// Joins the section's runs of tangent edges (not smooth all round): each
// run of two or more edges one edge between its corners.
void join_runs(MergeSection& section, const Loop& loop) {
  const std::size_t n = loop.edges.size();
  std::vector<bool> joins(n, false);
  for (std::size_t k = 0; k + 1 < n; ++k) {
    joins[k] = tangent_join(loop.edges[k], loop.edges[k + 1]);
  }
  if (loop.closed && n > 1) {
    joins[n - 1] = tangent_join(loop.edges[n - 1], loop.edges[0]);
  }
  // From the start of the run the wire's first edge is in.
  std::size_t first = 0;
  if (loop.closed) {
    for (std::size_t guard = 0; guard < n && joins[(first + n - 1) % n]; ++guard) {
      first = (first + n - 1) % n;
    }
  }
  std::vector<std::pair<std::size_t, std::size_t>> runs; // first edge, edges
  bool any = false;
  for (std::size_t done = 0, at = first; done < n;) {
    std::size_t count = 1;
    while (done + count < n && joins[(at + count - 1) % n]) {
      ++count;
    }
    runs.emplace_back(at, count);
    any = any || count > 1;
    done += count;
    at = (at + count) % n;
  }
  if (!any) {
    return;
  }
  BRep_Builder builder;
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  NamedWire named;
  std::vector<std::pair<TopoDS_Edge, std::vector<TopoDS_Edge>>> sources;
  for (const auto& [at, count] : runs) {
    std::vector<TopoDS_Edge> run;
    for (std::size_t j = 0; j < count; ++j) {
      run.push_back(loop.edges[(at + j) % n]);
    }
    TopoDS_Edge edge = run.front();
    if (count > 1) {
      edge = edge_between(joined_curve(run, false), TopExp::FirstVertex(run.front(), true),
                          TopExp::LastVertex(run.back(), true));
      sources.emplace_back(edge, run);
    }
    builder.Add(wire, edge);
    if (const std::optional<std::string>& name = loop.names[at]) {
      named.edges.emplace_back(edge, *name);
    }
  }
  wire.Closed(loop.closed);
  named.wire = wire;
  section.named = named;
  section.sources = sources;
}

} // namespace

std::vector<TopoDS_Edge> source_edges(const std::vector<std::pair<TopoDS_Edge, std::vector<TopoDS_Edge>>>& sources,
                                      const TopoDS_Edge& edge) {
  for (const auto& [joined, from] : sources) {
    if (joined.IsSame(edge)) {
      return from;
    }
  }
  return {edge};
}

bool merge_tangent_edges(std::vector<MergeSection>& sections) {
  const std::size_t count = sections.size();
  std::vector<Work> work(count);
  std::optional<std::size_t> anchor;
  std::optional<std::size_t> first_curve;
  bool all_smooth = true;
  for (std::size_t i = 0; i < count; ++i) {
    if (sections[i].point) {
      continue;
    }
    Work& w = work[i];
    w.loop = loop_of(sections[i].named);
    if (w.loop.edges.empty()) {
      all_smooth = false;
      continue;
    }
    if (!first_curve) {
      first_curve = i;
    }
    bool smooth = w.loop.closed;
    for (std::size_t k = 0; smooth && k < w.loop.edges.size(); ++k) {
      smooth = tangent_join(w.loop.edges[k], w.loop.edges[(k + 1) % w.loop.edges.size()]);
    }
    w.smooth = smooth;
    if (smooth) {
      w.ring = w.loop.edges;
    } else {
      all_smooth = false;
      join_runs(sections[i], w.loop);
      if (!anchor) {
        anchor = i;
      }
    }
  }
  if (!first_curve) {
    return false;
  }
  if (!anchor) {
    anchor = first_curve;
  }

  // Each section placed after its neighbour towards the anchor: the same
  // way round it, a smooth one starting where the ray from its centre
  // towards the neighbour's start meets it.
  const auto place = [&](std::size_t i, std::optional<std::size_t> from) {
    Work& w = work[i];
    const std::vector<TopoDS_Edge> edges = w.smooth ? w.ring : loop_of(sections[i].named).edges;
    w.placed = placement_of(sections[i].named.wire, edges);
    w.normal = w.placed.normal;
    if (!w.normal) {
      return;
    }
    if (from && work[*from].normal) {
      if (opposed(*work[*from].normal, *w.normal, work[*from].placed.centre, w.placed.centre)) {
        w.normal = w.normal->Reversed();
      }
    }
    w.turn = sense(edges, w.placed.centre, *w.normal);
    if (!w.smooth || !from || !work[*from].normal) {
      return;
    }
    const Work& before = work[*from];
    if (w.turn != before.turn) {
      w.ring = turned(w.ring);
      w.turn = before.turn;
    }
    const gp_Vec towards =
        carried(gp_Vec(before.placed.centre, before.placed.seam), *before.normal, *w.normal);
    const gp_Pnt target = w.placed.centre.Translated(towards);
    if (const auto at = crossing(w.ring, w.placed.centre, *w.normal, towards, target)) {
      w.ring = from_point(w.ring, at->first, at->second);
    }
    w.placed.seam = end_of(w.ring.front(), true).first;
  };
  place(*anchor, std::nullopt);
  std::optional<std::size_t> last = anchor;
  for (std::size_t i = *anchor + 1; i < count; ++i) {
    if (!sections[i].point && !work[i].loop.edges.empty()) {
      place(i, last);
      last = i;
    }
  }
  last = anchor;
  for (std::size_t i = *anchor; i-- > 0;) {
    if (!sections[i].point && !work[i].loop.edges.empty()) {
      place(i, last);
      last = i;
    }
  }

  // The smooth sections joined into one closed edge each, named after the
  // edge whose name sorts first.
  for (std::size_t i = 0; i < count; ++i) {
    Work& w = work[i];
    if (sections[i].point || !w.smooth) {
      continue;
    }
    const occ::handle<Geom_BSplineCurve> curve = joined_curve(w.ring, true);
    const TopoDS_Vertex seam = BRepBuilderAPI_MakeVertex(curve->StartPoint()).Vertex();
    const TopoDS_Edge edge = edge_between(curve, seam, seam);
    BRep_Builder builder;
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    builder.Add(wire, edge);
    wire.Closed(true);
    NamedWire named;
    named.wire = wire;
    // A ring has no first edge of its own (the sketch's loop may start
    // anywhere round it): the name that sorts first, whatever the start.
    std::optional<std::string> first_name;
    for (const std::optional<std::string>& name : w.loop.names) {
      if (name && (!first_name || *name < *first_name)) {
        first_name = name;
      }
    }
    if (first_name) {
      named.edges.emplace_back(edge, *first_name);
    }
    sections[i].named = named;
    sections[i].sources = {{edge, w.loop.edges}};
    sections[i].smooth = true;
  }
  return all_smooth;
}

namespace {

// The point at the fraction `f` along the edge as its wire runs it.
gp_Pnt along_edge(const TopoDS_Edge& edge, double f) {
  const BRepAdaptor_Curve curve(edge);
  const double a = curve.FirstParameter();
  const double b = curve.LastParameter();
  return curve.Value(reversed(edge) ? b - (b - a) * f : a + (b - a) * f);
}

// Two sections' planes are at an angle when the sine of the angle between
// their normals is more than this.
constexpr double kAngledPlanes = 1.0e-6;

// A closed section to align: its edges as the wire runs them, its centre
// and its plane's normal (the same way as its neighbours').
struct Ring {
  std::vector<TopoDS_Edge> edges;
  gp_Pnt centre;
  gp_Dir normal;
};

} // namespace

bool align_closed_sections(std::vector<TopoDS_Wire>& wires, bool parallel_too) {
  if (wires.size() < 2) {
    return false;
  }
  std::vector<Ring> rings;
  std::size_t edges = 0;
  for (const TopoDS_Wire& wire : wires) {
    if (!BRep_Tool::IsClosed(wire)) {
      return false;
    }
    Ring ring;
    for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
      ring.edges.push_back(it.Current());
    }
    if (ring.edges.empty() || (edges != 0 && ring.edges.size() != edges)) {
      return false;
    }
    edges = ring.edges.size();
    const Placement placed = placement_of(wire, ring.edges);
    if (!placed.normal) {
      return false;
    }
    ring.centre = placed.centre;
    ring.normal = *placed.normal;
    rings.push_back(std::move(ring));
  }
  // Sections side by side stay OCCT's to match, as before.
  bool angled = parallel_too;
  for (std::size_t i = 1; i < rings.size(); ++i) {
    angled = angled || gp_Vec(rings[i - 1].normal).Crossed(gp_Vec(rings[i].normal)).Magnitude() > kAngledPlanes;
  }
  if (!angled) {
    return false;
  }
  // Each section after the one before: its normal the same way along the
  // way between them (`opposed`), running the same way round it, and
  // starting at the vertex that, with the section turned into the plane
  // before and its centre on that one's, puts its vertices and its edges'
  // points nearest to those of the section before.
  const double turn = sense(rings.front().edges, rings.front().centre, rings.front().normal);
  for (std::size_t i = 1; i < rings.size(); ++i) {
    const Ring& before = rings[i - 1];
    Ring& ring = rings[i];
    if (opposed(before.normal, ring.normal, before.centre, ring.centre)) {
      ring.normal = ring.normal.Reversed();
    }
    if (sense(ring.edges, ring.centre, ring.normal) != turn) {
      ring.edges = turned(ring.edges);
    }
    const auto in_before = [&](const gp_Pnt& p) {
      return before.centre.Translated(carried(gp_Vec(ring.centre, p), ring.normal, before.normal));
    };
    std::size_t best = 0;
    double least = std::numeric_limits<double>::infinity();
    for (std::size_t j = 0; j < edges; ++j) {
      double sum = 0.0;
      for (std::size_t k = 0; k < edges; ++k) {
        for (int s = 0; s < 4; ++s) {
          const double f = s / 4.0;
          sum += along_edge(before.edges[k], f).Distance(in_before(along_edge(ring.edges[(j + k) % edges], f)));
        }
      }
      if (sum < least) {
        least = sum;
        best = j;
      }
    }
    std::rotate(ring.edges.begin(), ring.edges.begin() + static_cast<std::ptrdiff_t>(best), ring.edges.end());
  }
  for (std::size_t i = 1; i < rings.size(); ++i) {
    BRep_Builder builder;
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    for (const TopoDS_Edge& edge : rings[i].edges) {
      builder.Add(wire, edge);
    }
    wire.Closed(true);
    wires[i] = wire;
  }
  return true;
}

// --- Chains of tangent edges joined C1 for other features (mitcad#5969)

bool runs_on_smoothly(const TopoDS_Edge& a, const TopoDS_Edge& b) {
  if (BRep_Tool::Degenerated(a) || BRep_Tool::Degenerated(b)) {
    return false;
  }
  return end_of(a, false).first.Distance(end_of(b, true).first) <= kJoinGap && tangent_join(a, b);
}

occ::handle<Geom_BSplineCurve> joined_tangent_edges(const std::vector<TopoDS_Edge>& edges, bool closed,
                                                    const std::string& subject) {
  return joined_curve(edges, closed, subject);
}

} // namespace mitcad::geometry::detail
