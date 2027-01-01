// SPDX-License-Identifier: MIT
#include "rolled_rim.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <exception>
#include <memory>
#include <new>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepFeat_SplitShape.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <ElCLib.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAPI_PointsToBSplineSurface.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeFix_Edge.hxx>
#include <ShapeFix_Face.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax1.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/naming.hpp"

namespace mitcad::geometry::detail {
namespace {

constexpr double kPi = 3.14159265358979323846;
// Stations along the far edge where the ball is looked for, to find where
// it rests on the edge.
constexpr int kStations = 240;
// Sections of the rounding's face along the path, and points on each arc.
constexpr int kRows = 41;
constexpr int kColumns = 11;
// Angles of the ball's centre round the far edge looked at per station.
constexpr int kAngles = 180;

// A plane or a cylinder: the face across a strip's edge, or a face at its
// ends.
struct Support {
  bool plane = true;
  gp_Pln pln;
  gp_Cylinder cylinder;
  // Whether the face's normal out of the material is the plane's own normal
  // (its x direction across its y direction), or a cylinder's radius
  // outwards.
  bool outward = true;
};

std::optional<Support> support_of(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  const bool forward = face.Orientation() != TopAbs_REVERSED;
  Support support;
  if (surface.GetType() == GeomAbs_Plane) {
    support.pln = surface.Plane();
    support.outward = forward;
  } else if (surface.GetType() == GeomAbs_Cylinder) {
    support.plane = false;
    support.cylinder = surface.Cylinder();
    support.outward = support.cylinder.Position().Direct() == forward;
  } else {
    return std::nullopt;
  }
  return support;
}

gp_Dir own_normal(const gp_Pln& pln) { return pln.Position().XDirection().Crossed(pln.Position().YDirection()); }

// The part of the vector from a cylinder's axis to the point square to it.
gp_Vec off_axis(const gp_Cylinder& cylinder, const gp_Pnt& p) {
  const gp_Ax1 axis = cylinder.Axis();
  const gp_Vec from(axis.Location(), p);
  return from - gp_Vec(axis.Direction()) * from.Dot(gp_Vec(axis.Direction()));
}

// How far the point lies out of the face's material from its surface
// (negative inside).
double outside_by(const Support& support, const gp_Pnt& p) {
  double d = 0.0;
  if (support.plane) {
    d = gp_Vec(support.pln.Location(), p).Dot(gp_Vec(own_normal(support.pln)));
  } else {
    d = off_axis(support.cylinder, p).Magnitude() - support.cylinder.Radius();
  }
  return support.outward ? d : -d;
}

// The surface's point nearest to `p` (off a cylinder's axis).
gp_Pnt foot_on(const Support& support, const gp_Pnt& p) {
  if (support.plane) {
    const gp_Dir n = own_normal(support.pln);
    return p.Translated(gp_Vec(n) * -gp_Vec(support.pln.Location(), p).Dot(gp_Vec(n)));
  }
  const gp_Vec radial = off_axis(support.cylinder, p);
  return p.Translated(radial.Normalized() * (support.cylinder.Radius() - radial.Magnitude()));
}

// The face's normal out of the material at its point nearest to `p`.
gp_Dir out_of(const Support& support, const gp_Pnt& p) {
  const gp_Dir n = support.plane ? own_normal(support.pln) : gp_Dir(off_axis(support.cylinder, p));
  return support.outward ? n : n.Reversed();
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, true);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int count = 0;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// A strip's edge and what its rounding rests on.
struct Strip {
  int edge = -1;
  int strip = -1;
  int across = -1;
  TopoDS_Edge own;
  TopoDS_Edge rim;
  Support face_across;
  gp_Pln plane;
  // The strip's normal out of the material.
  gp_Dir up;
  occ::handle<Geom_Curve> curve; // the far edge's
  double first = 0.0;
  double last = 0.0;
  // The far edge's direction along the strip's boundary (the strip on its
  // left seen from out of the material) is its curve's.
  bool rim_forward = true;
  // Into the strip is up across the direction along its boundary, or the
  // other way.
  bool into_left = true;
  // +1 for a concave edge (the ball out of the material), -1 for a convex
  // one.
  double side = 1.0;
  double radius = 0.0;
};

// The ball at a station of the far edge: its centre, its contact on the face
// across the edge, the far edge's point it rests on.
struct Station {
  double t = 0.0;
  gp_Pnt rim;
  gp_Pnt centre;
  gp_Pnt contact;
};

// Into the strip from the far edge's point at `t`, square to the edge in the
// strip's plane; none where the edge has no direction there.
std::optional<std::pair<gp_Pnt, gp_Vec>> rim_point(const Strip& strip, double t) {
  gp_Pnt p;
  gp_Vec d1;
  strip.curve->D1(t, p, d1);
  if (!(d1.Magnitude() > 1.0e-12)) {
    return std::nullopt;
  }
  gp_Vec along = d1.Normalized();
  if (!strip.rim_forward) {
    along.Reverse();
  }
  gp_Vec into = gp_Vec(strip.up).Crossed(along);
  if (!(into.Magnitude() > 1.0e-9)) {
    return std::nullopt;
  }
  into.Normalize();
  if (!strip.into_left) {
    into.Reverse();
  }
  return std::make_pair(p, into);
}

// The ball resting on the far edge at `t`, its centre past the edge (away
// from the strip) and not below the strip's plane on its side: the one
// angle round the edge at which it touches the face across the edge. None
// where there is no such angle or more than one. `level` takes the angle at
// which the centre lies in the strip's plane (the rounding's end).
std::optional<Station> station_at(const Strip& strip, double t, bool level = false) {
  const std::optional<std::pair<gp_Pnt, gp_Vec>> at = rim_point(strip, t);
  if (!at) {
    return std::nullopt;
  }
  const gp_Pnt& p = at->first;
  const gp_Vec& into = at->second;
  const double r = strip.radius;
  const gp_Vec lift = gp_Vec(strip.up) * strip.side;
  const auto centre_at = [&](double angle) {
    return p.Translated(into * (r * std::cos(angle)) + lift * (r * std::sin(angle)));
  };
  const auto gap = [&](double angle) { return strip.side * outside_by(strip.face_across, centre_at(angle)) - r; };
  double found = -1.0;
  if (level) {
    found = kPi;
  } else {
    // From square above the edge (cos 0) to level with the strip past it.
    int roots = 0;
    double low = 0.5 * kPi;
    double g_low = gap(low);
    for (int k = 1; k <= kAngles; ++k) {
      const double high = 0.5 * kPi + 0.5 * kPi * k / kAngles;
      const double g_high = gap(high);
      if ((g_low < 0.0) != (g_high < 0.0)) {
        double a = low;
        double b = high;
        double g_a = g_low;
        for (int i = 0; i < 80; ++i) {
          const double m = 0.5 * (a + b);
          const double g_m = gap(m);
          if ((g_m < 0.0) == (g_a < 0.0)) {
            a = m;
            g_a = g_m;
          } else {
            b = m;
          }
        }
        found = 0.5 * (a + b);
        ++roots;
      }
      low = high;
      g_low = g_high;
    }
    // (At level the ball is no longer above the strip's plane: its end.)
    if (roots != 1 || !(found < kPi - 1.0e-12)) {
      return std::nullopt;
    }
  }
  Station station;
  station.t = t;
  station.rim = p;
  station.centre = centre_at(found);
  if (!strip.face_across.plane && !(off_axis(strip.face_across.cylinder, station.centre).Magnitude() > 1.0e-9)) {
    return std::nullopt;
  }
  station.contact = foot_on(strip.face_across, station.centre);
  return station;
}

// The strip of a selected edge, where the edge's one face is a plane bounded
// by it and one more edge meeting it at both ends, and the other face a plane
// or a cylinder.
std::optional<Strip> strip_of(const Shape& body, int edge, double radius) {
  const std::array<int, 2> faces = body.edge_faces(edge);
  if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
    return std::nullopt;
  }
  const TopoDS_Edge& own = body.edge(edge);
  TopoDS_Vertex a;
  TopoDS_Vertex b;
  TopExp::Vertices(own, a, b);
  if (a.IsNull() || b.IsNull() || a.IsSame(b) || BRep_Tool::Degenerated(own)) {
    return std::nullopt;
  }
  for (int k = 0; k < 2; ++k) {
    const TopoDS_Face& face = body.face(faces[static_cast<std::size_t>(k)]);
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane || count_of(face, TopAbs_WIRE) != 1) {
      continue;
    }
    Strip strip;
    strip.edge = edge;
    strip.strip = faces[static_cast<std::size_t>(k)];
    strip.across = faces[static_cast<std::size_t>(1 - k)];
    strip.own = own;
    strip.radius = radius;
    bool own_forward = true;
    int others = 0;
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& e = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(e)) {
        continue;
      }
      if (e.IsSame(own)) {
        own_forward = e.Orientation() != TopAbs_REVERSED;
        continue;
      }
      ++others;
      strip.rim = e;
      strip.rim_forward = e.Orientation() != TopAbs_REVERSED;
    }
    if (others != 1) {
      continue;
    }
    TopoDS_Vertex c;
    TopoDS_Vertex d;
    TopExp::Vertices(strip.rim, c, d);
    if (!((c.IsSame(a) && d.IsSame(b)) || (c.IsSame(b) && d.IsSame(a)))) {
      continue;
    }
    const std::optional<Support> plane = support_of(face);
    const std::optional<Support> across = support_of(body.face(strip.across));
    if (!plane || !across) {
      continue;
    }
    strip.plane = plane->pln;
    strip.up = plane->outward ? own_normal(plane->pln) : own_normal(plane->pln).Reversed();
    strip.face_across = *across;
    strip.curve = BRep_Tool::Curve(strip.rim, strip.first, strip.last);
    if (strip.curve.IsNull() || !(strip.last - strip.first > Precision::PConfusion())) {
      continue;
    }
    // Into the strip from the far edge's middle (the material of a face lies
    // on the left of its boundary seen from out of it): checked.
    const double middle = 0.5 * (strip.first + strip.last);
    const BRepAdaptor_Curve own_curve(own);
    const gp_Pnt own_middle = own_curve.Value(0.5 * (own_curve.FirstParameter() + own_curve.LastParameter()));
    bool checked = false;
    for (const bool left : {true, false}) {
      strip.into_left = left;
      const std::optional<std::pair<gp_Pnt, gp_Vec>> at = rim_point(strip, middle);
      if (!at) {
        break;
      }
      const double width = at->first.Distance(own_middle);
      const gp_Pnt inside = at->first.Translated(at->second * (0.25 * width));
      if (width > Precision::Confusion() &&
          BRepClass_FaceClassifier(face, inside, Precision::Confusion()).State() == TopAbs_IN) {
        checked = true;
        break;
      }
    }
    if (!checked) {
      continue;
    }
    // Concave where the strip runs from the edge out of the material of the
    // face across it.
    const double own_t = 0.5 * (own_curve.FirstParameter() + own_curve.LastParameter());
    gp_Pnt m;
    gp_Vec d1;
    own_curve.D1(own_t, m, d1);
    if (!(d1.Magnitude() > 1.0e-12)) {
      continue;
    }
    gp_Vec along = d1.Normalized();
    if (!own_forward) {
      along.Reverse();
    }
    gp_Vec into = gp_Vec(strip.up).Crossed(along);
    if (!(into.Magnitude() > 1.0e-9)) {
      continue;
    }
    into.Normalize();
    if (!strip.into_left) {
      into.Reverse();
    }
    const double lean = into.Dot(gp_Vec(out_of(strip.face_across, m)));
    if (std::abs(lean) < 1.0e-6) {
      continue;
    }
    strip.side = lean > 0.0 ? 1.0 : -1.0;
    return strip;
  }
  return std::nullopt;
}

// The faces of the body that meet the face across the edge at the strip's
// ends, along its other edge there.
std::optional<std::vector<int>> end_faces(const Shape& body, const Strip& strip) {
  TopoDS_Vertex ends[2];
  TopExp::Vertices(strip.own, ends[0], ends[1]);
  std::vector<int> found;
  for (const TopoDS_Vertex& end : ends) {
    int here = -1;
    for (TopExp_Explorer it(body.face(strip.across), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& e = TopoDS::Edge(it.Current());
      if (e.IsSame(strip.own) || BRep_Tool::Degenerated(e)) {
        continue;
      }
      TopoDS_Vertex a;
      TopoDS_Vertex b;
      TopExp::Vertices(e, a, b);
      if (!a.IsSame(end) && !b.IsSame(end)) {
        continue;
      }
      const int index = body.edge_index(e);
      if (index < 0) {
        return std::nullopt;
      }
      const std::array<int, 2> faces = body.edge_faces(index);
      const int other = faces[0] == strip.across ? faces[1] : faces[0];
      if (other < 0 || other == strip.across || other == strip.strip || (here >= 0 && here != other)) {
        return std::nullopt;
      }
      here = other;
    }
    if (here < 0) {
      return std::nullopt;
    }
    if (std::find(found.begin(), found.end(), here) == found.end()) {
      found.push_back(here);
    }
  }
  return found;
}

// The region a rounding adds or takes away cut by the face at the strip's
// ends (region_cut_at_ends): its new faces (the rounding, the two pieces on
// that face's surface) and the edges the face across is split along.
struct CutAtEnds {
  TopoDS_Face rounding;
  std::array<TopoDS_Face, 2> ends;
  // The edges the face across is split along, from the edge's one end
  // vertex or a point on the face's edge there to the other's: the
  // contacts' curve, and where it crosses the end face's surface past the
  // face across's edge with it, that edge's curve on from the vertex.
  std::vector<TopoDS_Edge> splitting;
};

// The body with the region of `parts` added or taken away without a
// boolean: the region's other faces lie on the strip and the face across,
// and its rounding meets the face across tangentially and the face at the
// strip's ends at a point, where the booleans widened the edges or left the
// strip. The face across is split along the contacts' curve, the strip and
// the face across's piece beside the edge leave, and the rounding and the
// two pieces on the face at the ends (named after it) are sewn in. Null
// where that is not one valid closed solid.
ShapePtr assembled(const Shape& body, const Strip& strip, int end, const CutAtEnds& parts, const std::string& name) {
  const double r = strip.radius;
  const TopoDS_Face& across = body.face(strip.across);
  BRepBuilderAPI_MakeWire chain;
  for (TopoDS_Edge edge : parts.splitting) {
    ShapeFix_Edge().FixAddPCurve(edge, across, false);
    chain.Add(edge);
    if (!chain.IsDone()) {
      return nullptr;
    }
  }
  BRepFeat_SplitShape split(body.occt());
  if (parts.splitting.size() == 1) {
    split.Add(parts.splitting.front(), across);
  } else {
    split.Add(chain.Wire(), across);
  }
  split.Build();
  if (!split.IsDone()) {
    return nullptr;
  }
  // The faces kept, each with the body's face it comes from.
  std::vector<std::pair<TopoDS_Face, int>> kept;
  for (int f = 0; f < body.face_count(); ++f) {
    if (f == strip.strip) {
      continue;
    }
    const TopoDS_Face& face = body.face(f);
    const NCollection_List<TopoDS_Shape>& pieces = split.Modified(face);
    if (pieces.IsEmpty()) {
      kept.emplace_back(face, f);
      continue;
    }
    int dropped = 0;
    for (const TopoDS_Shape& piece : pieces) {
      bool beside = false;
      if (f == strip.across) {
        for (TopExp_Explorer it(piece, TopAbs_EDGE); it.More() && !beside; it.Next()) {
          beside = it.Current().IsSame(strip.own);
        }
      }
      if (beside) {
        ++dropped;
        continue;
      }
      kept.emplace_back(TopoDS::Face(piece), f);
    }
    if (f == strip.across && dropped != 1) {
      return nullptr;
    }
  }
  for (const double sewn : {1.0e-5, 1.0e-4}) {
    BRepBuilderAPI_Sewing sewing(sewn * std::max(1.0, r));
    for (const auto& [face, from] : kept) {
      sewing.Add(face);
    }
    sewing.Add(parts.rounding);
    sewing.Add(parts.ends[0]);
    sewing.Add(parts.ends[1]);
    sewing.Perform();
    const TopoDS_Shape sewed = sewing.SewedShape();
    if (sewing.NbFreeEdges() != 0 || count_of(sewed, TopAbs_SHELL) != 1) {
      continue;
    }
    TopExp_Explorer it(sewed, TopAbs_SHELL);
    const TopoDS_Shell shell = TopoDS::Shell(it.Current());
    BRepBuilderAPI_MakeSolid made(shell);
    if (!made.IsDone()) {
      continue;
    }
    TopoDS_Solid solid = made.Solid();
    if (volume_of(solid) < 0.0) {
      BRepBuilderAPI_MakeSolid reversed(TopoDS::Shell(shell.Reversed()));
      if (!reversed.IsDone()) {
        continue;
      }
      solid = reversed.Solid();
    }
    const auto sewn_face = [&](const TopoDS_Shape& face) {
      return sewing.IsModified(face) ? sewing.Modified(face) : face;
    };
    std::vector<Shape::NamedFace> named;
    for (const auto& [face, from] : kept) {
      named.push_back({sewn_face(face), body.face_names(from)});
    }
    named.push_back({sewn_face(parts.rounding), {name}});
    named.push_back({sewn_face(parts.ends[0]), body.face_names(end)});
    named.push_back({sewn_face(parts.ends[1]), body.face_names(end)});
    const bool valid = BRepCheck_Analyzer(solid, true, true).IsValid();
    if (!valid) {
      continue;
    }
    return std::make_shared<Shape>(solid, named);
  }
  return nullptr;
}

// A curve through the points (none where fewer than two are apart).
occ::handle<Geom_Curve> curve_through(const std::vector<gp_Pnt>& given) {
  std::vector<gp_Pnt> points;
  for (const gp_Pnt& p : given) {
    if (points.empty() || points.back().Distance(p) > 1.0e-9) {
      points.push_back(p);
    } else if (&p == &given.back()) {
      points.back() = p;
    }
  }
  if (points.size() < 2) {
    return nullptr;
  }
  occ::handle<NCollection_HArray1<gp_Pnt>> array =
      new NCollection_HArray1<gp_Pnt>(1, static_cast<int>(points.size()));
  for (std::size_t i = 0; i < points.size(); ++i) {
    array->SetValue(static_cast<int>(i) + 1, points[i]);
  }
  GeomAPI_Interpolate through(array, false, 1.0e-9);
  through.Perform();
  if (!through.IsDone()) {
    return nullptr;
  }
  return occ::handle<Geom_Curve>(through.Curve());
}

// An edge of `curve` between two vertices, at the parameters of their points
// on it (in the curve's order).
std::optional<TopoDS_Edge> edge_between(const occ::handle<Geom_Curve>& curve, const TopoDS_Vertex& a,
                                        const TopoDS_Vertex& b) {
  GeomAPI_ProjectPointOnCurve on_a(BRep_Tool::Pnt(a), curve);
  GeomAPI_ProjectPointOnCurve on_b(BRep_Tool::Pnt(b), curve);
  if (on_a.NbPoints() == 0 || on_b.NbPoints() == 0) {
    return std::nullopt;
  }
  const double pa = on_a.LowerDistanceParameter();
  const double pb = on_b.LowerDistanceParameter();
  BRepBuilderAPI_MakeEdge made = pa < pb ? BRepBuilderAPI_MakeEdge(curve, a, b, pa, pb)
                                         : BRepBuilderAPI_MakeEdge(curve, b, a, pb, pa);
  if (!made.IsDone()) {
    return std::nullopt;
  }
  return made.Edge();
}

// The face of `surface` bounded by the edges (in a connected order), with
// its edges' curves on the surface added.
std::optional<TopoDS_Face> face_within(const occ::handle<Geom_Surface>& surface,
                                       const std::vector<TopoDS_Edge>& edges) {
  BRepBuilderAPI_MakeWire wire;
  for (const TopoDS_Edge& edge : edges) {
    wire.Add(edge);
    if (!wire.IsDone()) {
      return std::nullopt;
    }
  }
  BRepBuilderAPI_MakeFace face(surface, wire.Wire(), false);
  if (!face.IsDone()) {
    return std::nullopt;
  }
  // (The wire's sense in the surface's parameters: the face is what it
  // bounds, not the rest of the surface.)
  ShapeFix_Face fix(face.Face());
  fix.Perform();
  fix.FixOrientation();
  return fix.Face();
}

// The region the rounding adds or takes away where it runs past the face at
// the strip's ends (`end`, whose surface holds the far edge there) at both
// ends, cut by that face at once: the rounding's face on its surface
// (`rounding`, the arcs from the contacts to the far edge between the ball's
// ends `start` and `stop`) bounded by the far edge, the two curves where the
// face's surface cuts it and the contacts' curve between them; the strip;
// the face across between the edge, the face's edges with it and the
// contacts' curve; and on the face's surface the two pieces between the far
// edge, its curves with the rounding and its edges with the face across. A
// boolean cut by that surface misses its section: the rounding touches it
// where the ball ends on the far edge. None where it cannot be built so.
std::optional<CutAtEnds> region_cut_at_ends(const Shape& body, const Strip& strip, int end,
                                               const Support& at_end, double keep_sign, double ta, double tb,
                                               const Station& start, const Station& stop,
                                               const occ::handle<Geom_Surface>& rounding) {
  const double r = strip.radius;
  const auto kept_by = [&](const gp_Pnt& p) { return keep_sign * outside_by(at_end, p); };
  // The far edge's ends (the strip's points) and the face across's edges
  // with the end face there.
  const gp_Pnt rim_first = strip.curve->Value(strip.first);
  const gp_Pnt rim_last = strip.curve->Value(strip.last);
  TopoDS_Vertex own_ends[2];
  TopExp::Vertices(strip.own, own_ends[0], own_ends[1]);
  std::array<TopoDS_Vertex, 2> ends_by_rim; // at the far edge's first and last point
  for (const TopoDS_Vertex& v : own_ends) {
    const gp_Pnt p = BRep_Tool::Pnt(v);
    (p.Distance(rim_first) < p.Distance(rim_last) ? ends_by_rim[0] : ends_by_rim[1]) = v;
  }
  if (ends_by_rim[0].IsNull() || ends_by_rim[1].IsNull()) {
    return std::nullopt;
  }
  std::array<int, 2> sides{-1, -1};
  for (std::size_t k = 0; k < 2; ++k) {
    for (TopExp_Explorer it(body.face(strip.across), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& e = TopoDS::Edge(it.Current());
      if (e.IsSame(strip.own) || BRep_Tool::Degenerated(e)) {
        continue;
      }
      TopoDS_Vertex a;
      TopoDS_Vertex b;
      TopExp::Vertices(e, a, b);
      if (a.IsSame(ends_by_rim[k]) || b.IsSame(ends_by_rim[k])) {
        sides[k] = body.edge_index(e);
      }
    }
    const int index = sides[k];
    if (index < 0) {
      return std::nullopt;
    }
    const std::array<int, 2> faces = body.edge_faces(index);
    if (faces[0] != end && faces[1] != end) {
      return std::nullopt;
    }
  }
  // Where the contacts' curve crosses the end face's surface near each end.
  const auto contact_kept = [&](double t) -> std::optional<double> {
    const std::optional<Station> at = station_at(strip, t);
    if (!at) {
      return std::nullopt;
    }
    return kept_by(at->contact);
  };
  const double middle_t = 0.5 * (ta + tb);
  const std::optional<double> at_middle = contact_kept(middle_t);
  if (!at_middle || !(*at_middle > 0.0)) {
    return std::nullopt;
  }
  const auto crossing = [&](double outside, double inside) -> std::optional<double> {
    for (int i = 0; i < 80; ++i) {
      const double m = 0.5 * (outside + inside);
      const std::optional<double> value = contact_kept(m);
      if (!value) {
        return std::nullopt;
      }
      (*value > 0.0 ? inside : outside) = m;
    }
    return 0.5 * (outside + inside);
  };
  // (From each end, just inside it, where the ball still rests on the edge.)
  const std::optional<double> tca = crossing(ta + 1.0e-9 * (tb - ta), middle_t);
  const std::optional<double> tcb = crossing(tb - 1.0e-9 * (tb - ta), middle_t);
  if (!tca || !tcb || !(*tca < *tcb)) {
    return std::nullopt;
  }
  // The rounding's point where the end face's surface cuts its arc at `t`:
  // from its contact (past the face) to the far edge, where the arc comes to
  // the face's side; the far edge's point where none does before it.
  const auto cut_on_arc = [&](const Station& s) {
    const gp_Vec from(s.centre, s.contact);
    const gp_Vec to(s.centre, s.rim);
    const gp_Vec turn = from.Crossed(to);
    if (!(turn.Magnitude() > 1.0e-12 * r * r) || kept_by(s.contact) >= 0.0) {
      return kept_by(s.contact) >= 0.0 ? s.contact : s.rim;
    }
    const gp_Ax1 axis(s.centre, gp_Dir(turn));
    const double angle = from.Angle(to);
    const auto point = [&](double phi) { return s.centre.Translated(from.Rotated(axis, phi)); };
    const double least = 1.0e-9 * std::max(1.0, r);
    double low = 0.0;
    for (int k = 1; k < 400; ++k) {
      const double phi = angle * k / 400.0;
      if (kept_by(point(phi)) > least) {
        double high = phi;
        for (int i = 0; i < 80; ++i) {
          const double m = 0.5 * (low + high);
          (kept_by(point(m)) > 0.0 ? high : low) = m;
        }
        return point(0.5 * (low + high));
      }
      low = phi;
    }
    return s.rim;
  };
  // The curves: the end face's on the rounding from each far edge's end to
  // the crossing, the contacts' between the crossings.
  constexpr int kCut = 21;
  std::vector<gp_Pnt> cut_a{start.rim};
  std::vector<gp_Pnt> cut_b{stop.rim};
  for (int i = 1; i < kCut; ++i) {
    const double share = 0.5 * (1.0 - std::cos(kPi * i / (kCut - 1)));
    const std::optional<Station> a = station_at(strip, ta + (*tca - ta) * share);
    const std::optional<Station> b = station_at(strip, tb + (*tcb - tb) * share);
    if (!a || !b) {
      return std::nullopt;
    }
    cut_a.push_back(i + 1 == kCut ? a->contact : cut_on_arc(*a));
    cut_b.push_back(i + 1 == kCut ? b->contact : cut_on_arc(*b));
  }
  // (The crossings on the face across's edges with the end face, or on
  // their curves past the edge's ends.)
  std::array<gp_Pnt, 2> crossings;
  std::array<bool, 2> past{false, false};
  for (std::size_t k = 0; k < 2; ++k) {
    const gp_Pnt& p = k == 0 ? cut_a.back() : cut_b.back();
    double f = 0.0;
    double l = 0.0;
    const occ::handle<Geom_Curve> side_curve = BRep_Tool::Curve(body.edge(sides[k]), f, l);
    if (side_curve.IsNull()) {
      return std::nullopt;
    }
    GeomAPI_ProjectPointOnCurve on(p, side_curve);
    if (on.NbPoints() == 0 || on.LowerDistance() > 1.0e-6 * std::max(1.0, r)) {
      return std::nullopt;
    }
    crossings[k] = on.NearestPoint();
    double at = on.LowerDistanceParameter();
    if (side_curve->IsPeriodic()) {
      at = ElCLib::InPeriod(at, f, f + side_curve->Period());
    }
    const double slack = 1.0e-9 * std::max(1.0, std::abs(l - f));
    past[k] = at < f - slack || at > l + slack;
  }
  cut_a.back() = crossings[0];
  cut_b.back() = crossings[1];
  constexpr int kMid = 31;
  std::vector<gp_Pnt> contacts{crossings[0]};
  for (int i = 1; i + 1 < kMid; ++i) {
    const double share = 0.5 * (1.0 - std::cos(kPi * i / (kMid - 1)));
    const std::optional<Station> at = station_at(strip, *tca + (*tcb - *tca) * share);
    if (!at) {
      return std::nullopt;
    }
    contacts.push_back(at->contact);
  }
  contacts.push_back(crossings[1]);
  const occ::handle<Geom_Curve> curve_a = curve_through(cut_a);
  const occ::handle<Geom_Curve> curve_b = curve_through(cut_b);
  const occ::handle<Geom_Curve> curve_mid = curve_through(contacts);
  if (curve_a.IsNull() || curve_b.IsNull() || curve_mid.IsNull()) {
    return std::nullopt;
  }
  // The vertices and edges.
  const TopoDS_Vertex va = ends_by_rim[0];
  const TopoDS_Vertex vb = ends_by_rim[1];
  const TopoDS_Vertex pa = BRepBuilderAPI_MakeVertex(strip.curve->Value(ta)).Vertex();
  const TopoDS_Vertex pb = BRepBuilderAPI_MakeVertex(strip.curve->Value(tb)).Vertex();
  const TopoDS_Vertex qa = BRepBuilderAPI_MakeVertex(crossings[0]).Vertex();
  const TopoDS_Vertex qb = BRepBuilderAPI_MakeVertex(crossings[1]).Vertex();
  double ef = 0.0;
  double el = 0.0;
  const occ::handle<Geom_Curve> own_curve = BRep_Tool::Curve(strip.own, ef, el);
  if (own_curve.IsNull()) {
    return std::nullopt;
  }
  const bool own_from_a = own_curve->Value(ef).Distance(BRep_Tool::Pnt(va)) <
                          own_curve->Value(ef).Distance(BRep_Tool::Pnt(vb));
  BRepBuilderAPI_MakeEdge own_edge(own_curve, own_from_a ? va : vb, own_from_a ? vb : va, ef, el);
  BRepBuilderAPI_MakeEdge rim_a(strip.curve, va, pa, strip.first, ta);
  BRepBuilderAPI_MakeEdge rim_mid(strip.curve, pa, pb, ta, tb);
  BRepBuilderAPI_MakeEdge rim_b(strip.curve, pb, vb, tb, strip.last);
  if (!own_edge.IsDone() || !rim_a.IsDone() || !rim_mid.IsDone() || !rim_b.IsDone()) {
    return std::nullopt;
  }
  std::array<std::optional<TopoDS_Edge>, 2> side_edges;
  for (std::size_t k = 0; k < 2; ++k) {
    double f = 0.0;
    double l = 0.0;
    const occ::handle<Geom_Curve> side_curve = BRep_Tool::Curve(body.edge(sides[k]), f, l);
    side_edges[k] = edge_between(side_curve, k == 0 ? va : vb, k == 0 ? qa : qb);
  }
  const std::optional<TopoDS_Edge> cut_edge_a = edge_between(curve_a, pa, qa);
  const std::optional<TopoDS_Edge> cut_edge_b = edge_between(curve_b, pb, qb);
  const std::optional<TopoDS_Edge> contact_edge = edge_between(curve_mid, qa, qb);
  if (!side_edges[0] || !side_edges[1] || !cut_edge_a || !cut_edge_b || !contact_edge) {
    return std::nullopt;
  }
  // The faces.
  const std::optional<TopoDS_Face> rounding_face =
      face_within(rounding, {rim_mid.Edge(), *cut_edge_b, *contact_edge, *cut_edge_a});
  const std::optional<TopoDS_Face> strip_face = face_within(
      new Geom_Plane(strip.plane), {own_edge.Edge(), rim_b.Edge(), rim_mid.Edge(), rim_a.Edge()});
  const std::optional<TopoDS_Face> across_face = face_within(
      BRep_Tool::Surface(body.face(strip.across)), {own_edge.Edge(), *side_edges[1], *contact_edge, *side_edges[0]});
  const occ::handle<Geom_Surface> end_surface = BRep_Tool::Surface(body.face(end));
  const std::optional<TopoDS_Face> end_a = face_within(end_surface, {rim_a.Edge(), *cut_edge_a, *side_edges[0]});
  const std::optional<TopoDS_Face> end_b = face_within(end_surface, {rim_b.Edge(), *cut_edge_b, *side_edges[1]});
  if (!rounding_face || !strip_face || !across_face || !end_a || !end_b) {
    return std::nullopt;
  }
  for (const double sewn : {1.0e-5, 1.0e-4}) {
    BRepBuilderAPI_Sewing sewing(sewn * std::max(1.0, r));
    for (const TopoDS_Face* face : {&*rounding_face, &*strip_face, &*across_face, &*end_a, &*end_b}) {
      sewing.Add(*face);
    }
    sewing.Perform();
    const TopoDS_Shape sewed = sewing.SewedShape();
    if (sewing.NbFreeEdges() != 0 || count_of(sewed, TopAbs_SHELL) != 1 || count_of(sewed, TopAbs_FACE) != 5) {
      continue;
    }
    TopExp_Explorer it(sewed, TopAbs_SHELL);
    const TopoDS_Shell shell = TopoDS::Shell(it.Current());
    BRepBuilderAPI_MakeSolid made(shell);
    if (!made.IsDone()) {
      continue;
    }
    TopoDS_Solid solid = made.Solid();
    if (volume_of(solid) < 0.0) {
      BRepBuilderAPI_MakeSolid reversed(TopoDS::Shell(shell.Reversed()));
      if (!reversed.IsDone()) {
        continue;
      }
      solid = reversed.Solid();
    }
    if (volume_of(solid) > 0.0) {
      std::vector<TopoDS_Edge> splitting;
      if (past[0]) {
        splitting.push_back(*side_edges[0]);
      }
      splitting.push_back(*contact_edge);
      if (past[1]) {
        splitting.push_back(*side_edges[1]);
      }
      return CutAtEnds{*rounding_face, {*end_a, *end_b}, splitting};
    }
  }
  return std::nullopt;
}

// The rounding of one strip's edge on `body`; null where it does not apply.
ShapePtr rolled_on_rim(const std::string& feature, const Shape& body, int edge, double radius) {
  const std::optional<Strip> found = strip_of(body, edge, radius);
  if (!found) {
    return nullptr;
  }
  const Strip& strip = *found;
  const double r = radius;
  const double tolerance = 1.0e-7 * std::max(1.0, r);
  // Where along the far edge the ball rests on it: one run of stations
  // round its middle, ending inside it on both sides.
  const auto t_of = [&](int j) { return strip.first + (strip.last - strip.first) * j / kStations; };
  std::vector<char> rests(static_cast<std::size_t>(kStations) + 1, 0);
  for (int j = 0; j <= kStations; ++j) {
    rests[static_cast<std::size_t>(j)] = station_at(strip, t_of(j)) ? 1 : 0;
  }
  const int mid = kStations / 2;
  if (!rests[static_cast<std::size_t>(mid)]) {
    return nullptr;
  }
  int ja = mid;
  while (ja > 0 && rests[static_cast<std::size_t>(ja - 1)]) {
    --ja;
  }
  int jb = mid;
  while (jb < kStations && rests[static_cast<std::size_t>(jb + 1)]) {
    ++jb;
  }
  if (ja == 0 || jb == kStations) {
    return nullptr;
  }
  const auto end_between = [&](double inside, double outside) {
    for (int i = 0; i < 80; ++i) {
      const double m = 0.5 * (inside + outside);
      if (station_at(strip, m)) {
        inside = m;
      } else {
        outside = m;
      }
    }
    return inside;
  };
  const double ta = end_between(t_of(ja), t_of(ja - 1));
  const double tb = end_between(t_of(jb), t_of(jb + 1));
  // At each end the ball's centre lies in the strip's plane, touching the
  // face across the edge there: the rounding's end arc lies in the plane.
  const std::optional<Station> start = station_at(strip, ta, true);
  const std::optional<Station> stop = station_at(strip, tb, true);
  if (!start || !stop) {
    return nullptr;
  }
  for (const Station* end : {&*start, &*stop}) {
    const double off = std::abs(end->centre.Distance(end->contact) - r);
    const double above = std::abs(gp_Vec(strip.plane.Location(), end->contact).Dot(gp_Vec(strip.up)));
    if (off > 1.0e-6 * std::max(1.0, r) || above > 1.0e-6 * std::max(1.0, r)) {
      return nullptr;
    }
  }
  // The ball lies out of the material (a concave edge) or in it (a convex
  // one) where the rounding is made and past the far edge, where the face
  // beyond must leave it room: its centre, inside its arc, and inside it
  // past the far edge in the section (a convex ball may stand out of a thin
  // wall behind it, which does not touch the rounding).
  BRepClass3d_SolidClassifier in_body(body.occt());
  for (const double share : {0.25, 0.5, 0.75}) {
    const std::optional<Station> at = station_at(strip, ta + share * (tb - ta));
    if (!at) {
      return nullptr;
    }
    const gp_Vec from(at->centre, at->contact);
    const gp_Vec to(at->centre, at->rim);
    const gp_Vec turn = from.Crossed(to);
    if (!(turn.Magnitude() > 1.0e-9 * r * r)) {
      return nullptr;
    }
    const gp_Ax1 axis(at->centre, gp_Dir(turn));
    const double angle = from.Angle(to);
    std::vector<gp_Pnt> probes{at->centre};
    for (const double past : {0.5 * angle, angle + 10.0 * kPi / 180.0, angle + 20.0 * kPi / 180.0,
                              angle + 30.0 * kPi / 180.0}) {
      probes.push_back(at->centre.Translated(from.Rotated(axis, past) * 0.9));
    }
    for (const gp_Pnt& probe : probes) {
      in_body.Perform(probe, tolerance);
      const TopAbs_State state = in_body.State();
      if (state != (strip.side > 0.0 ? TopAbs_OUT : TopAbs_IN)) {
        return nullptr;
      }
    }
  }
  // The sections, about evenly along the ball's path: near each end the
  // ball rises with the square root of the way along the far edge, so the
  // stations close in on the ends as the square of their share.
  std::vector<Station> rows{*start};
  for (int i = 1; i + 1 < kRows; ++i) {
    const double share = 0.5 * (1.0 - std::cos(kPi * i / (kRows - 1)));
    const std::optional<Station> at = station_at(strip, ta + (tb - ta) * share);
    if (!at) {
      return nullptr;
    }
    rows.push_back(*at);
  }
  rows.push_back(*stop);
  // The rounding: each section's arc of the ball from its contact to the far
  // edge (both on the circle where the ball touches its path's envelope).
  NCollection_Array2<gp_Pnt> grid(1, kRows, 1, kColumns);
  for (int i = 0; i < kRows; ++i) {
    const Station& s = rows[static_cast<std::size_t>(i)];
    const gp_Vec from(s.centre, s.contact);
    const gp_Vec to(s.centre, s.rim);
    const gp_Vec turn = from.Crossed(to);
    if (!(turn.Magnitude() > 1.0e-9 * r * r)) {
      return nullptr;
    }
    const double angle = from.Angle(to);
    const gp_Ax1 axis(s.centre, gp_Dir(turn));
    for (int k = 0; k < kColumns; ++k) {
      grid.SetValue(i + 1, k + 1, s.contact.Rotated(axis, angle * k / (kColumns - 1)));
    }
    grid.SetValue(i + 1, kColumns, s.rim);
  }
  GeomAPI_PointsToBSplineSurface fit(grid, 3, 8, GeomAbs_C2, tolerance);
  if (!fit.IsDone() || fit.Surface().IsNull()) {
    return nullptr;
  }
  const occ::handle<Geom_Surface> rounding(fit.Surface());
  // The rounding runs past the face at the strip's ends at both ends, the
  // far edge lying on that face's surface there: its region cut by that face
  // (region_cut_at_ends) goes in place of the strip (assembled).
  const std::optional<std::vector<int>> at_ends = end_faces(body, strip);
  if (!at_ends || at_ends->size() != 1) {
    return nullptr;
  }
  const int end = at_ends->front();
  const std::optional<Support> support = support_of(body.face(end));
  if (!support) {
    return nullptr;
  }
  const BRepAdaptor_Curve own_curve(strip.own);
  const gp_Pnt own_middle = own_curve.Value(0.5 * (own_curve.FirstParameter() + own_curve.LastParameter()));
  const gp_Pnt rim_middle = strip.curve->Value(0.5 * (ta + tb));
  const gp_Pnt inside(0.5 * (rim_middle.XYZ() + own_middle.XYZ()));
  if (BRepClass_FaceClassifier(body.face(strip.strip), inside, Precision::Confusion()).State() != TopAbs_IN) {
    return nullptr;
  }
  const double keep_sign = outside_by(*support, inside) > 0.0 ? 1.0 : -1.0;
  const double on = 1.0e-6 * std::max(1.0, r);
  for (const Station* at : {&*start, &*stop}) {
    if (!(keep_sign * outside_by(*support, at->contact) < 0.0) || !(std::abs(outside_by(*support, at->rim)) < on)) {
      return nullptr;
    }
  }
  const std::optional<CutAtEnds> parts =
      region_cut_at_ends(body, strip, end, *support, keep_sign, ta, tb, *start, *stop, rounding);
  if (!parts) {
    return nullptr;
  }
  ShapePtr result = assembled(body, strip, end, *parts, face_name(feature, "fillet", body.edge_name(edge)));
  if (!result) {
    return nullptr;
  }
  const double change = volume_of(result->occt()) - volume_of(body.occt());
  if (!(strip.side * change > 0.0)) {
    return nullptr;
  }
  return result;
}

} // namespace

ShapePtr rolled_on_strip_rims(const std::string& feature, const Shape& body, const std::vector<MitredEdge>& edges) {
  if (edges.empty()) {
    return nullptr;
  }
  try {
    OCC_CATCH_SIGNALS
    std::vector<std::pair<std::string, double>> named;
    for (const MitredEdge& item : edges) {
      if (item.edge < 0 || item.edge >= body.edge_count() || !(item.radius > 0.0) ||
          body.edge_name(item.edge).empty()) {
        return nullptr;
      }
      named.emplace_back(body.edge_name(item.edge), item.radius);
    }
    // Every edge a strip's edge whose ball rests on its far edge, on the
    // body as given, before any is built.
    for (const MitredEdge& item : edges) {
      if (!strip_of(body, item.edge, item.radius)) {
        return nullptr;
      }
    }
    ShapePtr current;
    for (const auto& [name, radius] : named) {
      const Shape& on = current ? *current : body;
      const std::vector<int> found = on.find_edges(name);
      if (found.size() != 1) {
        return nullptr;
      }
      ShapePtr next = rolled_on_rim(feature, on, found.front(), radius);
      if (!next) {
        return nullptr;
      }
      current = std::move(next);
    }
    return current;
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    return nullptr;
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const std::exception&) {
    return nullptr;
  }
}

} // namespace mitcad::geometry::detail
