// SPDX-License-Identifier: MIT
#include "parting_draft.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <exception>
#include <limits>
#include <map>
#include <memory>
#include <new>
#include <stdexcept>
#include <string>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomConvert.hxx>
#include <GeomConvert_CompCurveToBSplineCurve.hxx>
#include <GeomLib.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BoundedSurface.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/tool.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "replace.hpp"
#include "shell_cavity.hpp"
#include "surface_ends.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

// How far apart in direction two edges may run at the vertex they share
// and still continue each other smoothly (radians).
constexpr double kSmoothJoin = 1.0e-2;
// How far a face must run from an edge of the parting line along the pull
// direction (or against it) to lie on that side of the edge: the cosine of
// the angle between the way into the face and the pull direction.
constexpr double kOnASide = 0.05;
// How far a drafted face's normal must turn from the pull direction at the
// parting line (the length of the unit normal's part square to the pull
// direction): a face square to the pull direction has no draft to take.
constexpr double kAcrossPull = 0.05;
// The spans of equal parameter length along each edge of a chain the
// drafted surface is built on, and the least and most along a chain.
constexpr int kSamplesPerEdge = 48;
constexpr int kLeastSamples = 64;
constexpr int kMostSamples = 480;
// The least draft angle (radians) a cone is made for (drafted_cone), and how
// near its apex it runs, as a share of the way there.
constexpr double kLeastCone = 1.0e-6;
constexpr double kShortOfApex = 0.99;
// How near to where its rulings meet a ruled drafted surface runs, as a share
// of the way there (rulings_meet).
constexpr double kShortOfMeeting = 0.9;
// How near a whole turn (radians) the arcs of a whole circle add up to.
constexpr double kWholeTurn = 1.0e-7;
constexpr double kTwoPi = 6.28318530717958647692;

using EdgesAt = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

bool holds(const std::vector<int>& list, int value) {
  return std::find(list.begin(), list.end(), value) != list.end();
}

// The edge's unit tangent at its end `vertex`, pointing from the vertex into
// the edge; empty for a degenerate or closed edge.
std::optional<gp_Vec> tangent_at(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  if (BRep_Tool::Degenerated(edge)) {
    return std::nullopt;
  }
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(edge, first, last);
  if (first.IsNull() || last.IsNull() || first.IsSame(last)) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve curve(edge);
  const double t = BRep_Tool::Parameter(vertex, edge);
  gp_Pnt point;
  gp_Vec along;
  curve.D1(t, point, along);
  if (along.Magnitude() < gp::Resolution()) {
    return std::nullopt;
  }
  along.Normalize();
  const double middle = (curve.FirstParameter() + curve.LastParameter()) / 2.0;
  return t < middle ? along : along.Reversed();
}

// True when the edges `a` and `b`, which share `vertex`, continue each other
// smoothly there (one runs on in the direction the other arrives in).
bool continues(const TopoDS_Edge& a, const TopoDS_Edge& b, const TopoDS_Vertex& vertex) {
  const std::optional<gp_Vec> from_a = tangent_at(a, vertex);
  const std::optional<gp_Vec> from_b = tangent_at(b, vertex);
  return from_a && from_b && from_a->Angle(from_b->Reversed()) < kSmoothJoin;
}

// True when the edges share an end where they continue each other smoothly.
bool joined(const TopoDS_Edge& a, const TopoDS_Edge& b) {
  TopoDS_Vertex a0;
  TopoDS_Vertex a1;
  TopoDS_Vertex b0;
  TopoDS_Vertex b1;
  TopExp::Vertices(a, a0, a1);
  TopExp::Vertices(b, b0, b1);
  for (const TopoDS_Vertex& vertex : {a0, a1}) {
    if (!vertex.IsNull() && (vertex.IsSame(b0) || vertex.IsSame(b1)) && continues(a, b, vertex)) {
      return true;
    }
  }
  return false;
}

// The edges with the edges that continue them smoothly end to end, and so
// on from those (Tangent Chain): at each end of an edge, the one other edge
// of the body that runs on from it there, where there is exactly one.
// `from` gets, for each edge, the place in the list of the edge it runs on
// from (-1 for the edges given), which comes before it.
std::vector<int> carried_on(const Shape& body, std::vector<int> edges, std::vector<int>& from) {
  from.assign(edges.size(), -1);
  EdgesAt at_vertex;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, at_vertex);
  for (std::size_t i = 0; i < edges.size(); ++i) {
    const TopoDS_Edge edge = body.edge(edges[i]);
    TopoDS_Vertex ends[2];
    TopExp::Vertices(edge, ends[0], ends[1]);
    for (const TopoDS_Vertex& vertex : ends) {
      if (vertex.IsNull() || !at_vertex.Contains(vertex)) {
        continue;
      }
      int next = -1;
      int count = 0;
      for (const TopoDS_Shape& other : at_vertex.FindFromKey(vertex)) {
        const int index = body.edge_index(other);
        if (index < 0 || index == edges[i]) {
          continue;
        }
        if (continues(edge, TopoDS::Edge(other), vertex)) {
          next = index;
          ++count;
        }
      }
      if (count == 1 && !holds(edges, next)) {
        edges.push_back(next);
        from.push_back(static_cast<int>(i));
      }
    }
  }
  return edges;
}

// The unit direction from the middle of the edge into the face, along the
// face and square to the edge; empty when none is found. The face lies to
// the left of its boundary edges, run in their direction in the face, seen
// from outside the material: the way in is the outward normal crossed with
// the edge's direction. (A point classified a hair beside the edge is not
// reliable on a curved edge whose boundary the classifier approximates.)
std::optional<gp_Vec> into_face(const TopoDS_Face& face, const TopoDS_Edge& edge) {
  TopoDS_Edge in_face;
  for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
    if (x.Current().IsSame(edge)) {
      in_face = TopoDS::Edge(x.Current());
      break;
    }
  }
  if (in_face.IsNull() || BRep_Tool::IsClosed(in_face, face)) {
    return std::nullopt;
  }
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(in_face, face, first, last);
  if (pcurve.IsNull()) {
    return std::nullopt;
  }
  const double t = (first + last) / 2.0;
  gp_Pnt2d uv;
  gp_Vec2d along_uv;
  pcurve->D1(t, uv, along_uv);
  const BRepAdaptor_Surface surface(face, false);
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(uv.X(), uv.Y(), at, du, dv);
  gp_Vec normal = du.Crossed(dv);
  gp_Vec along = du * along_uv.X() + dv * along_uv.Y();
  if (normal.Magnitude() < gp::Resolution() || along.Magnitude() < gp::Resolution()) {
    return std::nullopt;
  }
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  if (in_face.Orientation() == TopAbs_REVERSED) {
    along.Reverse();
  }
  const gp_Vec into = normal.Crossed(along);
  if (into.Magnitude() < gp::Resolution()) {
    return std::nullopt;
  }
  return into.Normalized();
}

// The side of the edge the face lies on: 1 along the pull direction, -1
// against it, 0 on neither (the face runs square to the pull direction
// from the edge).
int side_of(const Shape& body, int face, int edge, const gp_Dir& pull) {
  const std::optional<gp_Vec> into = into_face(body.face(face), body.edge(edge));
  const double along = into ? into->Dot(gp_Vec(pull)) : 0.0;
  return along >= kOnASide ? 1 : along <= -kOnASide ? -1 : 0;
}

// The parting line's edges joined end to end where they continue each other
// smoothly, in order along the line, with the drafted faces along it.
struct Chain {
  std::vector<int> edges;
  std::vector<int> faces;
};

std::vector<Chain> chains_of(const Shape& body, const std::vector<PartingFace>& faces,
                             std::map<int, int>& face_of) {
  std::vector<int> all;
  for (const PartingFace& drafted : faces) {
    for (const int e : drafted.edges) {
      if (!holds(all, e)) {
        all.push_back(e);
        face_of[e] = drafted.face;
      }
    }
  }
  std::vector<std::vector<int>> next_to(all.size());
  for (std::size_t i = 0; i < all.size(); ++i) {
    for (std::size_t j = i + 1; j < all.size(); ++j) {
      if (joined(body.edge(all[i]), body.edge(all[j]))) {
        next_to[i].push_back(static_cast<int>(j));
        next_to[j].push_back(static_cast<int>(i));
      }
    }
  }
  std::vector<bool> taken(all.size(), false);
  std::vector<Chain> chains;
  // Open chains first from an end, then the closed ones from any edge.
  for (const bool from_ends : {true, false}) {
    for (std::size_t start = 0; start < all.size(); ++start) {
      if (taken[start] || (from_ends && next_to[start].size() >= 2)) {
        continue;
      }
      Chain chain;
      int at = static_cast<int>(start);
      while (at >= 0) {
        taken[static_cast<std::size_t>(at)] = true;
        chain.edges.push_back(all[static_cast<std::size_t>(at)]);
        int following = -1;
        for (const int candidate : next_to[static_cast<std::size_t>(at)]) {
          if (!taken[static_cast<std::size_t>(candidate)]) {
            following = candidate;
            break;
          }
        }
        at = following;
      }
      for (const int e : chain.edges) {
        if (!holds(chain.faces, face_of[e])) {
          chain.faces.push_back(face_of[e]);
        }
      }
      chains.push_back(chain);
    }
  }
  // A face along two chains: its parting line turns a corner along it.
  for (std::size_t i = 0; i < chains.size(); ++i) {
    for (std::size_t j = i + 1; j < chains.size(); ++j) {
      for (const int f : chains[i].faces) {
        if (holds(chains[j].faces, f)) {
          const std::string name = primary_name(body, f);
          throw std::invalid_argument(face_error(
              name,
              "the parting line turns a corner along a drafted face; a face is drafted from a parting line "
              "that runs smoothly along it, so split the face at the corner",
              "the parting line turns a corner along face " + name));
        }
      }
    }
  }
  return chains;
}

// The chain's edges as one B-spline curve: the edges' own curves, joined
// end to end where they meet, their poles kept and no knot removed at the
// joins, so that the curve is the edges themselves. `tolerance` is how far
// apart the ends of two edges may lie where they meet (twice the largest
// tolerance of their vertices).
occ::handle<Geom_BSplineCurve> chain_curve(const Shape& body, const Chain& chain, double& tolerance) {
  std::vector<occ::handle<Geom_BSplineCurve>> pieces;
  int degree = 1;
  tolerance = Precision::Confusion();
  for (const int e : chain.edges) {
    const TopoDS_Edge& edge = body.edge(e);
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (curve.IsNull() || !(last > first)) {
      throw std::runtime_error("an edge of the parting line has no curve");
    }
    const occ::handle<Geom_TrimmedCurve> trimmed = new Geom_TrimmedCurve(curve, first, last);
    const occ::handle<Geom_BSplineCurve> piece = GeomConvert::CurveToBSplineCurve(trimmed);
    if (piece.IsNull()) {
      throw std::runtime_error("an edge of the parting line has no curve");
    }
    degree = std::max(degree, piece->Degree());
    pieces.push_back(piece);
    TopoDS_Vertex ends[2];
    TopExp::Vertices(edge, ends[0], ends[1]);
    for (const TopoDS_Vertex& vertex : ends) {
      if (!vertex.IsNull()) {
        tolerance = std::max(tolerance, 2.0 * BRep_Tool::Tolerance(vertex));
      }
    }
  }
  for (const occ::handle<Geom_BSplineCurve>& piece : pieces) {
    if (piece->Degree() < degree) {
      piece->IncreaseDegree(degree);
    }
  }
  GeomConvert_CompCurveToBSplineCurve joined(pieces.front());
  for (std::size_t i = 1; i < pieces.size(); ++i) {
    // Appended after the curve so far where it could go at either end (the
    // last edge of a closed line), its join kept at full multiplicity.
    if (!joined.Add(pieces[i], tolerance, true, true, degree)) {
      throw std::runtime_error("the edges of the parting line do not join into one line");
    }
  }
  return joined.BSplineCurve();
}

// Knots inserted into the curve (which leaves it as it is) until it has at
// least `spans` spans of equal parameter length, so that its poles lie
// close along it.
void refine(const occ::handle<Geom_BSplineCurve>& curve, int spans) {
  const double first = curve->FirstParameter();
  const double last = curve->LastParameter();
  const double same_knot = 1.0e-9 * (last - first);
  for (int k = 1; k < spans; ++k) {
    const double u = first + (last - first) * k / spans;
    bool known = false;
    for (int j = 1; j <= curve->NbKnots() && !known; ++j) {
      known = std::abs(curve->Knot(j) - u) < same_knot;
    }
    if (!known) {
      curve->InsertKnot(u, 1, same_knot);
    }
  }
}

// The parameter of each pole of the curve where it pulls the curve most
// (its Greville abscissa: the mean of the `degree` knots after its first).
std::vector<double> pole_parameters(const Geom_BSplineCurve& curve) {
  std::vector<double> flat;
  for (int j = 1; j <= curve.NbKnots(); ++j) {
    for (int m = 0; m < curve.Multiplicity(j); ++m) {
      flat.push_back(curve.Knot(j));
    }
  }
  const int degree = curve.Degree();
  std::vector<double> out;
  for (int i = 0; i < curve.NbPoles(); ++i) {
    double sum = 0.0;
    for (int k = 1; k <= degree; ++k) {
      sum += flat[static_cast<std::size_t>(i + k)];
    }
    out.push_back(std::clamp(sum / degree, curve.FirstParameter(), curve.LastParameter()));
  }
  return out;
}

// The edge of the chain nearest the point and where on it (relative
// parameter 0 to 1).
std::pair<int, double> nearest_edge(const Shape& body, const Chain& chain, const gp_Pnt& point) {
  int best = -1;
  double best_t = 0.5;
  double best_distance = std::numeric_limits<double>::max();
  const auto consider = [&](int e, double distance, double t) {
    if (distance < best_distance) {
      best = e;
      best_t = std::clamp(t, 0.0, 1.0);
      best_distance = distance;
    }
  };
  for (const int e : chain.edges) {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(body.edge(e), first, last);
    if (curve.IsNull() || !(last > first)) {
      continue;
    }
    consider(e, point.Distance(curve->Value(first)), 0.0);
    consider(e, point.Distance(curve->Value(last)), 1.0);
    GeomAPI_ProjectPointOnCurve projection(point, curve, first, last);
    if (projection.NbPoints() > 0) {
      consider(e, projection.LowerDistance(), (projection.LowerDistanceParameter() - first) / (last - first));
    }
  }
  if (best < 0) {
    throw std::runtime_error("the parting line could not be followed along its edges");
  }
  return {best, best_t};
}

// The drafted surface of a chain that is one whole circle square to the pull
// direction (the edge of a round body or of a bore, the silhouette of a body
// of revolution; mitcad#7003): exactly a cone about the pull direction
// through the circle, `reach` long both ways or nearly up to its apex. The
// ruled B-spline below is on the circle too, but off the cone away from it,
// and OCCT's volumes with its many poles were several mm3 out: a barrel
// drafted from its widest circle takes a ring of 1.8 mm3 and 0.02 mm off the
// side, which measured as nothing. Null for every other chain, and where the
// faces are not on one side of the circle all round it.
occ::handle<Geom_Surface> drafted_cone(const Shape& body, const Chain& chain, const std::map<int, int>& face_of,
                                       const gp_Dir& pull, double angle, double reach) {
  if (std::abs(angle) < kLeastCone) {
    return {};
  }
  std::optional<gp_Circ> circle;
  gp_Pnt start;
  double turned = 0.0;
  int side = 0; // 1: the material lies towards the axis, -1: away from it
  for (const int e : chain.edges) {
    const TopoDS_Edge& edge = body.edge(e);
    const auto drafted = face_of.find(e);
    const BRepAdaptor_Curve curve(edge);
    if (drafted == face_of.end() || curve.GetType() != GeomAbs_Circle) {
      return {};
    }
    const gp_Circ own = curve.Circle();
    if (!own.Axis().Direction().IsParallel(pull, Precision::Angular())) {
      return {};
    }
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    if (!circle) {
      circle = own;
      start = curve.Value(first);
    } else if (circle->Location().Distance(own.Location()) > Precision::Confusion() ||
               std::abs(circle->Radius() - own.Radius()) > Precision::Confusion()) {
      return {};
    }
    turned += last - first;
    constexpr int kPlaces = 8;
    for (int k = 0; k < kPlaces; ++k) {
      const double t = (k + 0.5) / kPlaces;
      const gp_Vec out(own.Location(), curve.Value(first + (last - first) * t));
      const double radial = gp_Vec(normal_on_edge(body.face(drafted->second), edge, t)).Dot(out) / own.Radius();
      const int here = radial > 0.0 ? 1 : -1;
      if (std::abs(radial) < kAcrossPull || (side != 0 && here != side)) {
        return {};
      }
      side = here;
    }
  }
  if (!circle || std::abs(turned - kTwoPi) > kWholeTurn) {
    return {};
  }
  // The face leans into the material along the pull direction: a body's side
  // towards the axis, a bore's wall away from it. The cone's axis points the
  // way it widens.
  const bool widens = (angle > 0.0) == (side < 0);
  const double half = std::abs(angle);
  const gp_Ax3 position(circle->Location(), widens ? pull : pull.Reversed(),
                        gp_Dir(gp_Vec(circle->Location(), start)));
  const double apex = circle->Radius() / std::sin(half);
  return new Geom_RectangularTrimmedSurface(new Geom_ConicalSurface(position, half, circle->Radius()),
                                            -std::min(reach, kShortOfApex * apex), reach, false);
}

// How far along the rulings from the line (`way` 1: along them, -1: against
// them) the ruled surface folds: where neighbouring rulings meet, its normal
// there less than half its size at the line and turning over past it. Null
// where they spread or only twist past one another. `parameters` and
// `rulings` are those of the line's poles.
std::optional<double> rulings_meet(const Geom_BSplineCurve& line, const std::vector<double>& parameters,
                                   const std::vector<gp_Vec>& rulings, double way) {
  std::optional<double> nearest;
  for (std::size_t i = 0; i < rulings.size(); ++i) {
    const std::size_t before = i > 0 ? i - 1 : i;
    const std::size_t after = i + 1 < rulings.size() ? i + 1 : i;
    const double step = parameters[after] - parameters[before];
    if (!(step > 0.0)) {
      continue;
    }
    gp_Pnt point;
    gp_Vec along;
    line.D1(parameters[i], point, along);
    // At t along the ruling the surface's normal is normal + t change.
    const gp_Vec ruling = rulings[i] * way;
    const gp_Vec normal = along.Crossed(ruling);
    const gp_Vec change = ((rulings[after] - rulings[before]) * (way / step)).Crossed(ruling);
    const double rate = change.SquareMagnitude();
    if (!(rate > 0.0)) {
      continue;
    }
    const double t = -normal.Dot(change) / rate;
    if (t > 0.0 && (normal + change * t).SquareMagnitude() <= 0.25 * normal.SquareMagnitude()) {
      nearest = nearest ? std::min(*nearest, t) : t;
    }
  }
  return nearest;
}

// `reach`, or short of where the rulings meet when that is nearer: a surface
// folded back through itself bounds no region (mitcad#7198: round the ends of
// a flat oval, of radius 2.7, rulings leaning in by 5 degrees meet 31 mm from
// the line, the body ending 9 mm from it and the reach 78 mm).
double short_of_meeting(const Geom_BSplineCurve& line, const std::vector<double>& parameters,
                        const std::vector<gp_Vec>& rulings, double way, double reach) {
  const std::optional<double> meet = rulings_meet(line, parameters, rulings, way);
  if (!meet || *meet >= reach) {
    return reach;
  }
  shell_trace("parting: the rulings meet " + std::to_string(*meet) + " mm from the line, their reach was " +
              std::to_string(reach) + " mm");
  return kShortOfMeeting * *meet;
}

// The surface through the chain whose normal out of the material makes
// `angle` with the plane square to the pull direction along the chain, on
// the pull side for a positive angle; each ruling lies in the plane of the
// pull direction and the drafted face's normal at its point, leaning into
// the material along the pull direction (by `angle` exactly where the
// chain runs square to the pull direction). A ruled B-spline: across, the chain's own curve (refined)
// with each pole moved `reach` both ways along the ruling at that pole (less
// where the rulings meet before that, short_of_meeting), so
// that the surface runs through the chain's curve exactly and the
// faces around meet it along the parting line's edges themselves; a surface
// fitted through points along the line would miss the line between them,
// and at a draft angle of a few degrees the faces it cuts would end a strip
// beside the line, many times wider than the miss. A whole circle square to
// the pull direction has the exact cone (drafted_cone).
occ::handle<Geom_Surface> drafted_surface(const Shape& body, const Chain& chain, const std::map<int, int>& face_of,
                                          const gp_Dir& pull, double angle, double reach) {
  if (const occ::handle<Geom_Surface> cone = drafted_cone(body, chain, face_of, pull, angle, reach); !cone.IsNull()) {
    return cone;
  }
  double tolerance = 0.0;
  const occ::handle<Geom_BSplineCurve> line = chain_curve(body, chain, tolerance);
  if (line->IsPeriodic()) {
    // Clamped at its ends (the same curve), so that each pole has one place.
    line->SetNotPeriodic();
  }
  refine(line, std::clamp(kSamplesPerEdge * static_cast<int>(chain.edges.size()), kLeastSamples, kMostSamples));
  const std::vector<double> parameters = pole_parameters(*line);
  const int columns = line->NbPoles();
  const bool closed = line->StartPoint().Distance(line->EndPoint()) <= tolerance;
  const double sine = std::sin(angle);
  const gp_Vec up(pull);
  std::vector<gp_Vec> rulings;
  for (int i = 0; i < columns; ++i) {
    const double u = parameters[static_cast<std::size_t>(i)];
    gp_Pnt point;
    gp_Vec along;
    line->D1(u, point, along);
    if (along.Magnitude() < gp::Resolution()) {
      throw std::runtime_error("the parting line has no direction at a point");
    }
    along.Normalize();
    // The drafted face at this point, its normal out of the material.
    const auto [index, t] = nearest_edge(body, chain, point);
    const auto drafted = face_of.find(index);
    if (drafted == face_of.end()) {
      throw std::runtime_error("the parting line could not be followed along its edges");
    }
    const TopoDS_Edge& edge = body.edge(index);
    const TopoDS_Face& face = body.face(drafted->second);
    const gp_Vec normal(normal_on_edge(face, edge, t));
    const std::string name = primary_name(body, drafted->second);
    // The face's normal across the pull direction: the way out of the
    // material square to the pull direction.
    gp_Vec across = normal - up * normal.Dot(up);
    if (across.Magnitude() < kAcrossPull) {
      throw std::invalid_argument(face_error(
          name, "a drafted face runs square to the pull direction at the parting line, so it has no draft to take",
          "face " + name + " runs square to the pull direction at the parting line"));
    }
    across.Normalize();
    // The ruling lies in the plane of the pull direction and the face's
    // normal, turned from the pull direction by `lean` into the material:
    // ruling = cos(lean) pull - sin(lean) across. It does not run along the
    // face sideways, which on a curved face would carry it off the face's
    // curve (a sideways run of d leaves a side of radius R by d^2 / 2R).
    // `lean` is such that the surface's normal T x ruling (T the parting
    // line's direction) makes `angle` with the plane square to the pull
    // direction: in the frame (across, side, pull), T = (tn, tw, tp),
    // sin(angle)^2 |T x ruling|^2 = (tw sin(lean))^2, a quadratic in
    // tan(lean) whose roots have opposite signs: the positive one leans a
    // positive angle into the material along the pull direction. Where the
    // parting line runs along the pull direction (tp near 1) it has no root
    // of that sign: the line is too steep for the angle.
    const gp_Vec side = up.Crossed(across);
    const double tn = along.Dot(across);
    const double tw = along.Dot(side);
    const double tp = along.Dot(up);
    const double k2 = sine * sine;
    const double qa = tw * tw * (1.0 - k2) - k2 * tp * tp;
    const double qb = -2.0 * k2 * tp * tn;
    const double qc = -k2 * (tw * tw + tn * tn);
    if (qa < 1.0e-9) {
      throw std::invalid_argument(face_error(
          name,
          "the parting line runs too steeply along the pull direction for the draft angle; a smaller angle or "
          "another pull direction drafts it",
          "the parting line along face " + name + " runs too steeply along the pull direction for the draft angle"));
    }
    const double root = std::sqrt(std::max(0.0, qb * qb - 4.0 * qa * qc));
    const double tangent = (sine >= 0.0 ? -qb + root : -qb - root) / (2.0 * qa);
    const double lean = std::atan(tangent);
    rulings.push_back(up * std::cos(lean) - across * std::sin(lean));
  }
  // A closed line: one pole and one ruling where it closes, so that the
  // surface closes too (its ends' poles lie within the edges' tolerance).
  std::vector<gp_Pnt> poles;
  for (int i = 1; i <= columns; ++i) {
    poles.push_back(line->Pole(i));
  }
  if (closed && columns > 2) {
    const gp_Pnt middle((poles.front().XYZ() + poles.back().XYZ()) / 2.0);
    poles.front() = middle;
    poles.back() = middle;
    const gp_Vec ruling = (rulings.front() + rulings.back()) / 2.0;
    rulings.front() = ruling;
    rulings.back() = ruling;
  }
  const double back = short_of_meeting(*line, parameters, rulings, -1.0, reach);
  const double ahead = short_of_meeting(*line, parameters, rulings, 1.0, reach);
  NCollection_Array2<gp_Pnt> grid(1, columns, 1, 2);
  NCollection_Array2<double> weights(1, columns, 1, 2);
  for (int i = 1; i <= columns; ++i) {
    const gp_Pnt& pole = poles[static_cast<std::size_t>(i - 1)];
    const gp_Vec& ruling = rulings[static_cast<std::size_t>(i - 1)];
    grid.SetValue(i, 1, pole.Translated(ruling * -back));
    grid.SetValue(i, 2, pole.Translated(ruling * ahead));
    weights.SetValue(i, 1, line->Weight(i));
    weights.SetValue(i, 2, line->Weight(i));
  }
  NCollection_Array1<double> u_knots(1, line->NbKnots());
  NCollection_Array1<int> u_mults(1, line->NbKnots());
  for (int j = 1; j <= line->NbKnots(); ++j) {
    u_knots.SetValue(j, line->Knot(j));
    u_mults.SetValue(j, line->Multiplicity(j));
  }
  NCollection_Array1<double> v_knots(1, 2);
  NCollection_Array1<int> v_mults(1, 2);
  v_knots.SetValue(1, 0.0);
  v_knots.SetValue(2, 1.0);
  v_mults.SetValue(1, 2);
  v_mults.SetValue(2, 2);
  const occ::handle<Geom_Surface> surface(
      line->IsRational()
          ? new Geom_BSplineSurface(grid, weights, u_knots, v_knots, u_mults, v_mults, line->Degree(), 1)
          : new Geom_BSplineSurface(grid, u_knots, v_knots, u_mults, v_mults, line->Degree(), 1));
  return surface;
}

// How far the rulings of a chain's drafted surface reach both ways: well
// past the chain's faces, so that the faces around cut the surface
// (Replace Face continues it further).
double reach_of(const Shape& body, const Chain& chain) {
  Bnd_Box box;
  for (const int f : chain.faces) {
    BRepBndLib::Add(body.face(f), box);
  }
  return box.IsVoid() ? 1.0 : 1.5 * std::sqrt(box.SquareExtent()) + 1.0;
}

// True when a face of one chain and a face of another share an edge: the
// drafted faces meet at a corner, a sharp one (where their parting edges
// continue each other smoothly they are one chain), as a pocket's walls
// do (mitcad#6032).
bool chains_meet(const Shape& body, const std::vector<Chain>& chains) {
  std::map<int, std::size_t> chain_of;
  for (std::size_t c = 0; c < chains.size(); ++c) {
    for (const int f : chains[c].faces) {
      chain_of.emplace(f, c);
    }
  }
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> at = body.edge_faces(e);
    const auto a = chain_of.find(at[0]);
    const auto b = chain_of.find(at[1]);
    if (a != chain_of.end() && b != chain_of.end() && a->second != b->second) {
      return true;
    }
  }
  return false;
}

// A point inside the face (not on its edges); none where none is found.
std::optional<gp_Pnt> point_inside(const TopoDS_Face& face) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  for (const int cells : {3, 8, 24}) {
    for (int a = 0; a < cells; ++a) {
      for (int b = 0; b < cells; ++b) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / cells, v0 + (v1 - v0) * (b + 0.5) / cells);
        if (inside.Perform(uv) == TopAbs_IN) {
          return surface.Value(uv.X(), uv.Y());
        }
      }
    }
  }
  return std::nullopt;
}

// The place in `surfaces` of the surface the face lies on (a point inside
// it within a micrometre, the nearest); -1 for none.
int surface_of(const TopoDS_Face& face, const std::vector<occ::handle<Geom_Surface>>& surfaces) {
  const std::optional<gp_Pnt> point = point_inside(face);
  if (!point) {
    return -1;
  }
  int best = -1;
  double nearest = std::max(1.0e-6, 10.0 * BRep_Tool::Tolerance(face));
  for (std::size_t i = 0; i < surfaces.size(); ++i) {
    GeomAPI_ProjectPointOnSurf projection(*point, surfaces[i]);
    if (projection.NbPoints() > 0 && projection.LowerDistance() < nearest) {
      nearest = projection.LowerDistance();
      best = static_cast<int>(i);
    }
  }
  return best;
}

// A drafted surface continued along its chain past the chain's ends by the
// rulings' reach, with matching tangents (the surface itself where it
// closes on itself along the chain). Replace Face's continuation of a
// target goes as far as the whole region and is checked against the
// surface; where that check fails it gives the surface back as it is (the
// reporter's pocket: the boss's round wall, a rational surface continued
// 3711 mm along a 15 mm rim), the surface ends at the chain's corners, and
// where the faces of two chains meet there and lean away from each other
// (a pocket's walls drafted out of the pocket going down), the long walls'
// surfaces met it nowhere and the region behind the boss's wall ran on
// round its ends into the boss and out of the body (mitcad#6032,
// mitcad#6385).
occ::handle<Geom_Surface> along_chain(const occ::handle<Geom_Surface>& surface, double reach) {
  occ::handle<Geom_BoundedSurface> longer = occ::down_cast<Geom_BoundedSurface>(surface->Copy());
  if (longer.IsNull()) {
    return surface;
  }
  if (ends_meet(longer, true)) {
    // One seam where it closes, not two ends in one place.
    say_closed(longer, true);
    return longer;
  }
  for (const bool after : {false, true}) {
    GeomLib::ExtendSurfByLength(longer, reach, 1, true, after);
  }
  return longer;
}

// The chains' faces drafted in one trim (mitcad#6032), where faces of
// different chains meet at corners (a pocket's walls drafted from its rim):
// each chain's surface continued past the chain's ends (as Replace Face
// continues a target of one face), all of them taking the faces' places at
// once, the region between closed by the faces around that are not
// drafted, so that each drafted surface ends where it crosses its
// neighbours'. One chain after another, each face met the faces drafted
// before it as a neighbour, their free-form surfaces continued a second
// time, and the continued surface of a face not drafted yet could run on
// through the parting edge of one drafted before it (two walls on one
// spline's surface, a boss between them): the trim found no region at the
// face ("the target does not meet the body where the faces are"). The
// surfaces are built on `body`, the faces replaced on `onto`; the drafted
// faces keep their names as one chain after another names them.
ShapePtr drafted_at_once(const std::string& feature, const Shape& body, const std::vector<Chain>& chains,
                         const std::map<int, int>& face_of, const gp_Dir& pull, double angle, const Shape& onto) {
  // The region the surfaces are continued through, as replace_by_slab
  // takes it for a target of one face: the body and the surfaces, enlarged.
  Bnd_Box around = box_of(onto.occt());
  std::vector<TopoDS_Face> sheets;
  for (const Chain& chain : chains) {
    const double reach = reach_of(body, chain);
    const occ::handle<Geom_Surface> surface = traced(
        "parting: a drafted surface", [&] { return drafted_surface(body, chain, face_of, pull, angle, reach); });
    sheets.push_back(BRepBuilderAPI_MakeFace(along_chain(surface, reach), Precision::Confusion()).Face());
    around.Add(box_of(sheets.back()));
  }
  around.Enlarge(0.25 * std::max(1.0, std::sqrt(around.SquareExtent())));
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  std::vector<occ::handle<Geom_Surface>> surfaces;
  std::vector<Shape::NamedFace> named;
  for (std::size_t c = 0; c < sheets.size(); ++c) {
    const TopoDS_Face continued =
        traced("parting: a drafted surface continued", [&] { return continued_face(sheets[c], around); });
    if (continued.IsSame(sheets[c])) {
      shell_trace("parting: the drafted surface of chain " + std::to_string(c) +
                  " could not be continued through the region; it reaches its rulings' reach past its chain's ends");
    }
    surfaces.push_back(BRep_Tool::Surface(continued));
    builder.Add(compound, continued);
    named.push_back({continued, NameList{"parting" + std::to_string(c)}});
  }
  const ShapePtr target = std::make_shared<Shape>(compound, named);
  // The faces on the body as it is now, by their names, and each chain's
  // names for its drafted faces.
  std::vector<NameList> names(chains.size());
  std::vector<int> now;
  std::string first;
  for (std::size_t c = 0; c < chains.size(); ++c) {
    for (const int f : chains[c].faces) {
      const std::string primary = primary_name(body, f);
      if (primary.empty()) {
        throw std::runtime_error("a face to draft has no name");
      }
      first = first.empty() ? primary : first;
      for (const std::string& name : body.face_names(f)) {
        if (std::find(names[c].begin(), names[c].end(), name) == names[c].end()) {
          names[c].push_back(name);
        }
      }
      for (const int index : onto.find_faces(primary)) {
        if (!holds(now, index)) {
          now.push_back(index);
        }
      }
    }
  }
  if (now.empty()) {
    throw std::runtime_error("a face to draft was lost before its draft");
  }
  const std::string marker = face_name(feature, "parting", first);
  // The drafted surfaces cross at the corners and divide the region into
  // several cells, handled together (mitcad#6822: the reported pocket's
  // eight, each measured against the whole body and then joined one beside
  // the other, took 7.5 to 8.6 s of the draft's 9.3 to 10.6 s; leaning the
  // other way the walls give one cell).
  const ShapePtr replaced =
      replace_by_slab(onto, now, Tool::of_body(target), marker, true, false, false, false, true);
  FaceNamer renamed(replaced->occt());
  std::vector<bool> drafted(chains.size(), false);
  TracedStep naming("parting: the drafted faces named");
  for (int i = 0; i < replaced->face_count(); ++i) {
    const NameList& own = replaced->face_names(i);
    if (std::any_of(own.begin(), own.end(), [&](const std::string& name) { return name_matches(name, marker); })) {
      const int c = surface_of(replaced->face(i), surfaces);
      if (c < 0) {
        throw std::runtime_error("a drafted face lies on none of the drafted surfaces");
      }
      drafted[static_cast<std::size_t>(c)] = true;
      for (const std::string& kept : names[static_cast<std::size_t>(c)]) {
        renamed.add(replaced->face(i), kept);
      }
    }
    for (const std::string& name : own) {
      if (!name_matches(name, marker)) {
        renamed.add(replaced->face(i), name);
      }
    }
  }
  if (std::find(drafted.begin(), drafted.end(), false) != drafted.end()) {
    throw std::runtime_error("the drafted surface does not meet the body where the faces are");
  }
  renamed.finish();
  naming.done();
  return renamed.shape();
}

} // namespace

std::vector<PartingFace> parting_faces(const Shape& body, const DraftSpec& spec, const gp_Dir& pull) {
  std::vector<int> edges;
  std::map<int, std::string> named;
  for (const std::string& name : spec.parting_edges) {
    const std::vector<int> found = body.find_edges(name);
    if (found.empty()) {
      throw std::invalid_argument(no_edge_error(name));
    }
    for (const int e : found) {
      if (!holds(edges, e)) {
        edges.push_back(e);
        named.emplace(e, name);
      }
    }
  }
  // The edges named; Tangent Chain adds the edges that continue them, the
  // faces given or not (mitcad#4819).
  const std::size_t picked = edges.size();
  std::vector<int> from(edges.size(), -1);
  if (spec.tangent_chain) {
    edges = carried_on(body, edges, from);
  }
  const auto name_of = [&](int e) {
    const auto it = named.find(e);
    return it != named.end() ? it->second : body.edge_name(e);
  };
  const std::vector<int> given =
      spec.faces.empty() ? std::vector<int>() : resolve_faces(body, spec.faces, "faces to draft");
  // Both sides of the parting line (mitcad#4819).
  const bool both = spec.angle2.has_value();
  std::vector<PartingFace> out;
  const auto add = [&out, &body](int face, int edge, bool other) {
    auto it = std::find_if(out.begin(), out.end(), [face](const PartingFace& p) { return p.face == face; });
    if (it == out.end()) {
      out.push_back({face, {}, other});
      it = out.end() - 1;
    } else if (it->other != other) {
      const std::string name = primary_name(body, face);
      throw std::invalid_argument(face_error(name, "a face to draft lies on both sides of the parting line",
                                             "face " + name + " lies on both sides of the parting line"));
    }
    it->edges.push_back(edge);
  };
  // The sides drafted at each edge, by its place in `edges` (1: the pull
  // side, -1: the other side): where the faces given there lie, which the
  // edges carried on from it keep.
  std::vector<std::vector<int>> sides(edges.size());
  for (std::size_t i = 0; i < edges.size(); ++i) {
    const int e = edges[i];
    const std::string name = name_of(e);
    const std::array<int, 2> at = body.edge_faces(e);
    if (at[0] < 0 || at[1] < 0 || at[0] == at[1]) {
      throw std::invalid_argument(edge_error(name, "an edge of the parting line must lie between two faces",
                                             "parting edge " + name + " does not lie between two faces"));
    }
    std::vector<int> wanted;
    if (!given.empty()) {
      const bool first = holds(given, at[0]);
      const bool second = holds(given, at[1]);
      if (first && second && !both) {
        throw std::invalid_argument(
            edge_error(name, "the faces on both sides of an edge of the parting line cannot both be drafted from it",
                       "both faces at parting edge " + name + " are among the faces to draft"));
      }
      if (first || second) {
        for (const int f : at) {
          if (!holds(given, f)) {
            continue;
          }
          const int side = side_of(body, f, e, pull);
          if (both && side == 0) {
            const std::string face = primary_name(body, f);
            throw std::invalid_argument(
                face_error(face, "a face to draft lies on neither side of the parting line along the pull direction",
                           "face " + face + " lies on neither side of the parting line along the pull direction"));
          }
          if (both && holds(wanted, side)) {
            throw std::invalid_argument(
                edge_error(name, "both faces beside an edge of the parting line lie on the same side of it",
                           "both faces at parting edge " + name + " lie on the same side of it"));
          }
          wanted.push_back(side);
          add(f, e, both && side < 0);
        }
        sides[i] = wanted;
        continue;
      }
      if (i < picked) {
        throw std::invalid_argument(edge_error(name, "an edge of the parting line borders none of the faces to draft",
                                               "parting edge " + name + " borders none of the faces to draft"));
      }
      // Carried on from an edge of the faces given: the faces on the same
      // sides here.
      for (const int side : sides[static_cast<std::size_t>(from[i])]) {
        if (side != 0) {
          wanted.push_back(side);
        }
      }
      if (wanted.empty()) {
        throw std::invalid_argument(edge_error(
            name, "the parting line runs on smoothly to an edge with no face on the side of the faces to draft",
            "parting edge " + name + " carried on by Tangent Chain has no face on the side of the faces to draft"));
      }
    } else if (both) {
      wanted = {1, -1};
    } else {
      wanted = {spec.other_side ? -1 : 1};
    }
    for (const int s : wanted) {
      // The drafted side: along the pull direction, or against it.
      const gp_Vec side = s > 0 ? gp_Vec(pull) : gp_Vec(pull.Reversed());
      std::array<double, 2> how_far{0.0, 0.0};
      for (const int k : {0, 1}) {
        const std::optional<gp_Vec> into = into_face(body.face(at[static_cast<std::size_t>(k)]), body.edge(e));
        how_far[static_cast<std::size_t>(k)] = into ? into->Dot(side) : 0.0;
      }
      const std::size_t k = how_far[0] >= how_far[1] ? 0 : 1;
      // Both faces run from the edge to the side not drafted (a wall and a
      // cap that both fall away from a rim, mitcad#5808): reversing the
      // side drafted cannot tell them apart either, so a one-sided draft
      // is pointed to the faces given, which name the one to draft.
      if (!both && how_far[0] <= -kOnASide && how_far[1] <= -kOnASide) {
        const std::string away = s < 0 ? "the pull side" : "the other side";
        throw std::invalid_argument(edge_error(
            name,
            "both faces beside an edge of the parting line lie on " + away +
                " of it; pick the face to draft in Faces",
            "both faces at parting edge " + name + " lie on " + away +
                " of it; give the face to draft in faces"));
      }
      // One-sided with no faces given, the faces given name the one to draft
      // (mitcad#5808): the refusals point to Faces, which One Side shows
      // (Two Sides and Symmetric have none). A face that leaves the edge
      // almost level (a top rising gently across a pocket's rim, beside the
      // wall that falls away from it, mitcad#6032) lies on neither side.
      const bool to_faces = !both && given.empty();
      const std::string pick = to_faces ? "; pick the face to draft in Faces" : "";
      const std::string give = to_faces ? "; give the face to draft in faces" : "";
      if (how_far[k] < kOnASide) {
        const std::string where = s < 0 ? "the other side" : "the pull side";
        throw std::invalid_argument(edge_error(
            name, "no face beside an edge of the parting line lies on " + where + " of it" + pick,
            "no face at parting edge " + name + " lies on " + where + " of it" + give));
      }
      if (how_far[1 - k] >= kOnASide) {
        throw std::invalid_argument(
            edge_error(name, "both faces beside an edge of the parting line lie on the drafted side of it" + pick,
                       "both faces at parting edge " + name + " lie on the drafted side of it" + give));
      }
      add(at[k], e, both && s < 0);
    }
    sides[i] = wanted;
  }
  for (const int f : given) {
    if (std::none_of(out.begin(), out.end(), [f](const PartingFace& p) { return p.face == f; })) {
      const std::string name = primary_name(body, f);
      throw std::invalid_argument(face_error(name, "a face to draft does not border the parting line",
                                             "face " + name + " does not border the parting line"));
    }
  }
  return out;
}

std::optional<std::vector<gp_Pln>> straight_parting_planes(const Shape& body, const std::vector<PartingFace>& faces,
                                                           const gp_Dir& pull) {
  std::vector<gp_Pln> planes;
  for (const PartingFace& drafted : faces) {
    if (!face_plane(body.face(drafted.face))) {
      return std::nullopt;
    }
    std::optional<gp_Lin> line;
    for (const int e : drafted.edges) {
      // A face that runs on smoothly across its parting line (a piece of a
      // split face beside the other piece, mitcad#4819): the kernel's draft
      // about the plane would carry the draft on into the face beyond the
      // line, which stays; the drafted surface leaves it.
      const std::array<int, 2> at = body.edge_faces(e);
      const int beyond = at[0] == drafted.face ? at[1] : at[0];
      if (beyond >= 0 && is_smooth(body.edge(e), body.face(drafted.face), body.face(beyond))) {
        return std::nullopt;
      }
      const BRepAdaptor_Curve curve(body.edge(e));
      if (curve.GetType() != GeomAbs_Line) {
        return std::nullopt;
      }
      const gp_Lin own = curve.Line();
      if (!line) {
        line = own;
      } else if (!own.Direction().IsParallel(line->Direction(), Precision::Angular()) ||
                 line->Distance(own.Location()) > Precision::Confusion()) {
        return std::nullopt;
      }
    }
    if (!line) {
      return std::nullopt;
    }
    const gp_Vec along(line->Direction());
    const gp_Vec across = gp_Vec(pull) - along * along.Dot(gp_Vec(pull));
    if (across.Magnitude() < 1.0e-6) {
      const std::string name = body.edge_name(drafted.edges.front());
      throw std::invalid_argument(edge_error(name, "an edge of the parting line runs along the pull direction",
                                             "parting edge " + name + " runs along the pull direction"));
    }
    planes.emplace_back(line->Location(), gp_Dir(across));
  }
  return planes;
}

ShapePtr parting_draft_by_surfaces(const std::string& feature, const Shape& body,
                                   const std::vector<PartingFace>& faces, const gp_Dir& pull, double angle,
                                   const ShapePtr& onto) {
  std::map<int, int> face_of;
  const std::vector<Chain> chains = chains_of(body, faces, face_of);
  ShapePtr current = onto ? onto : std::make_shared<Shape>(body);
  // Faces of different chains that meet at corners: drafted in one trim
  // (mitcad#6032); where that fails or gives an invalid body, one chain
  // after another as before, whose refusal stands.
  if (chains.size() > 1 && chains_meet(body, chains)) {
    try {
      const ShapePtr at_once = traced("parting: the faces drafted at once", [&] {
        return drafted_at_once(feature, body, chains, face_of, pull, angle, *current);
      });
      if (traced("parting: the check of the faces drafted at once",
                 [&] { return !check_finding(at_once->occt()); })) {
        return at_once;
      }
      shell_trace("parting: the chains drafted at once at their corners give an invalid body; drafted one after "
                  "another");
    } catch (const Cancelled&) {
      throw;
    } catch (const std::bad_alloc&) {
      throw;
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const Standard_Failure& failure) {
      shell_trace(std::string("parting: the chains drafted at once at their corners failed (") +
                  failure.what() + "); drafted one after another");
    } catch (const std::exception& error) {
      shell_trace(std::string("parting: the chains drafted at once at their corners failed (") + error.what() +
                  "); drafted one after another");
    }
  }
  for (const Chain& chain : chains) {
    TracedStep step("parting: one chain drafted alone");
    const occ::handle<Geom_Surface> surface =
        drafted_surface(body, chain, face_of, pull, angle, reach_of(body, chain));
    const TopoDS_Face target_face = BRepBuilderAPI_MakeFace(surface, Precision::Confusion()).Face();
    const std::string target_name = "parting";
    const ShapePtr target =
        std::make_shared<Shape>(target_face, std::vector<Shape::NamedFace>{{target_face, NameList{target_name}}});
    // The chain's faces on the body as it is now, by their names, and all
    // their names for the drafted face.
    NameList names;
    std::vector<int> now;
    std::string first;
    for (const int f : chain.faces) {
      const std::string primary = primary_name(body, f);
      if (primary.empty()) {
        throw std::runtime_error("a face to draft has no name");
      }
      first = first.empty() ? primary : first;
      for (const std::string& name : body.face_names(f)) {
        if (std::find(names.begin(), names.end(), name) == names.end()) {
          names.push_back(name);
        }
      }
      for (const int index : current->find_faces(primary)) {
        if (!holds(now, index)) {
          now.push_back(index);
        }
      }
    }
    if (now.empty()) {
      throw std::runtime_error("a face to draft was lost before its draft");
    }
    const std::string marker = face_name(feature, "parting", first);
    ShapePtr replaced;
    try {
      replaced = replace_by_slab(*current, now, Tool::of_face(target, target_name), marker);
    } catch (const NoRegion& failure) {
      // Once more with the drafted surface continued along the chain past
      // its ends and the neighbours on extrusions of curves that end
      // continued along their curves (mitcad#6385: the boss's round wall
      // of the reporter's pocket alone, drafted from its rim leaning into
      // the material, between two walls on pieces of a sketch spline that
      // end at its corners: nothing closed the region behind it there).
      // Whatever builds the first time builds as before.
      shell_trace(std::string("parting: ") + failure.what() +
                  "; again with the surface continued past the chain's ends and the neighbors along their curves");
      const TopoDS_Face longer_face =
          BRepBuilderAPI_MakeFace(along_chain(surface, reach_of(body, chain)), Precision::Confusion()).Face();
      const ShapePtr longer = std::make_shared<Shape>(
          longer_face, std::vector<Shape::NamedFace>{{longer_face, NameList{target_name}}});
      replaced = replace_by_slab(*current, now, Tool::of_face(longer, target_name), marker, true, false, false, true);
    }
    FaceNamer renamed(replaced->occt());
    bool drafted = false;
    for (int i = 0; i < replaced->face_count(); ++i) {
      for (const std::string& name : replaced->face_names(i)) {
        if (name_matches(name, marker)) {
          drafted = true;
          for (const std::string& kept : names) {
            renamed.add(replaced->face(i), kept);
          }
        } else {
          renamed.add(replaced->face(i), name);
        }
      }
    }
    if (!drafted) {
      throw std::runtime_error("the drafted surface does not meet the body where the faces are");
    }
    renamed.finish();
    current = renamed.shape();
    step.done();
  }
  return current;
}

occ::handle<Geom_Surface> chain_surface_continued(const occ::handle<Geom_Surface>& surface, double reach) {
  return along_chain(surface, reach);
}

} // namespace mitcad::geometry::detail
