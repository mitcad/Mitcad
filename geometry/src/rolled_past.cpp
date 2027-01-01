// SPDX-License-Identifier: MIT
#include "rolled_past.hpp"

#include <algorithm>
#include <cmath>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRep_Tool.hxx>
#include <ChFi3d.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomLProp_SLProps.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_State.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "blend_surfaces.hpp"
#include "face_select.hpp"
#include "history.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/naming.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using ShapeList = NCollection_List<TopoDS_Shape>;

// Sections across the edge in which the ball's centre is solved: the
// points the path of the centres is interpolated through (a circle of
// radius 6 through 32 points is within 1e-4 of the interpolation, well
// inside the walk's start tolerance; the walk solves the true ball in each
// section all the same).
constexpr int kStations = 32;

// Where section i lies along the edge (relative to its parameter range):
// half a step past the edge's start, so that the rounding's face, closed
// where the path of the centres starts, has its seam away from the seams
// of the faces beside it, which a revolved body has where the edge starts
// (with the two seams a hair apart, the split at the contacts left a piece
// of edge a few nanometres long there, and the face the ball rests on was
// not cut in two).
double relative_of(int i) {
  return (static_cast<double>(i) + 0.5) / kStations;
}
// The most faces beyond the narrow face that the ball rolls over before it
// comes to rest.
constexpr int kMostBeyond = 4;
// The ball's centre: how far it may be from the radius from either face,
// relative to the radius.
constexpr double kCentreTolerance = 1.0e-10;
// How far the rounding's contacts may be from the faces they split (its
// face is an approximation of the walked sections, kApproxTolerance of
// blend_surfaces.cpp, 1e-5), and the sewing of its face to them.
constexpr double kSplitFuzz = 5.0e-5;
constexpr double kSewing = 2.0e-4;

// A face beside the ball, with its surface and whether it is reversed in
// the solid (its normal out of the material against the surface's).
struct Support {
  TopoDS_Face face;
  Handle(Geom_Surface) surface;
  bool reversed = false;
};

Support support_of(const TopoDS_Shape& solid, const TopoDS_Face& face) {
  Support s;
  s.face = face;
  s.surface = BRep_Tool::Surface(face);
  TopAbs_Orientation orientation = face.Orientation();
  for (TopExp_Explorer ex(solid, TopAbs_FACE); ex.More(); ex.Next()) {
    if (ex.Current().IsSame(face)) {
      orientation = ex.Current().Orientation();
      break;
    }
  }
  s.reversed = orientation == TopAbs_REVERSED;
  return s;
}

// The point of the support's surface nearest p and the surface's unit
// normal there into the material. False where there is none.
bool nearest(const Support& s, const gp_Pnt& p, gp_Pnt& at, gp_Vec& inward) {
  if (s.surface.IsNull()) {
    return false;
  }
  GeomAPI_ProjectPointOnSurf projection(p, s.surface);
  if (!projection.IsDone() || projection.NbPoints() == 0) {
    return false;
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  GeomLProp_SLProps props(s.surface, u, v, 1, 1.0e-9);
  if (!props.IsNormalDefined()) {
    return false;
  }
  at = props.Value();
  const gp_Vec natural(props.Normal());
  inward = s.reversed ? natural : natural.Reversed();
  return true;
}

// The centre of the ball of `radius` touching both supports from inside
// the material, in the plane through `origin` spanned by the unit vectors
// x and y, from `guess`: Newton's method on the two distances, each face's
// tangent plane taken again where the ball touches it. None where it does
// not converge.
std::optional<gp_Pnt> centre_in_section(const Support& a, const Support& c, double radius, const gp_Pnt& origin,
                                        const gp_Vec& x, const gp_Vec& y, const gp_Pnt& guess) {
  const gp_Vec offset(origin, guess);
  gp_Pnt centre = origin.Translated(x * offset.Dot(x) + y * offset.Dot(y));
  const double tolerance = kCentreTolerance * std::max(1.0, radius);
  for (int i = 0; i < 100; ++i) {
    gp_Pnt pa;
    gp_Pnt pc;
    gp_Vec na;
    gp_Vec nc;
    if (!nearest(a, centre, pa, na) || !nearest(c, centre, pc, nc)) {
      return std::nullopt;
    }
    const double fa = gp_Vec(pa, centre).Dot(na) - radius;
    const double fc = gp_Vec(pc, centre).Dot(nc) - radius;
    if (std::abs(fa) <= tolerance && std::abs(fc) <= tolerance) {
      return centre;
    }
    const double j11 = na.Dot(x);
    const double j12 = na.Dot(y);
    const double j21 = nc.Dot(x);
    const double j22 = nc.Dot(y);
    const double det = j11 * j22 - j12 * j21;
    if (std::abs(det) < 1.0e-9) {
      return std::nullopt;
    }
    double sx = (-fa * j22 + fc * j12) / det;
    double sy = (-fc * j11 + fa * j21) / det;
    // (At most the radius a step, so that a far guess does not jump to
    // another sheet of a surface.)
    const double step = std::hypot(sx, sy);
    if (step > radius) {
      sx *= radius / step;
      sy *= radius / step;
    }
    centre.Translate(x * sx + y * sy);
  }
  return std::nullopt;
}

// Whether a point lies on the face (within its tolerance).
bool on_face(const gp_Pnt& p, const TopoDS_Face& face) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), face);
  return distance.IsDone() && distance.NbSolution() > 0 &&
         distance.Value() <= 1.0e-6 + BRep_Tool::Tolerance(face);
}

// Whether the ball centred at `centre` touches both supports inside their
// faces and its centre lies inside the body.
bool rests_on(const Support& a, const Support& c, const gp_Pnt& centre, const TopoDS_Shape& solid) {
  gp_Pnt pa;
  gp_Pnt pc;
  gp_Vec na;
  gp_Vec nc;
  if (!nearest(a, centre, pa, na) || !nearest(c, centre, pc, nc) || !on_face(pa, a.face) || !on_face(pc, c.face)) {
    return false;
  }
  BRepClass3d_SolidClassifier inside(solid, centre, 1.0e-7);
  return inside.State() == TopAbs_IN;
}

// A section across the edge: its point on the edge and two unit vectors
// spanning the plane normal to the edge there, x along the outward
// bisector of the two faces' normals.
struct Station {
  gp_Pnt at;
  gp_Vec x;
  gp_Vec y;
};

std::optional<Station> station_at(const TopoDS_Edge& edge, const TopoDS_Face& f1, const TopoDS_Face& f2,
                                  double relative) {
  const BRepAdaptor_Curve curve(edge);
  const double t = curve.FirstParameter() + relative * (curve.LastParameter() - curve.FirstParameter());
  gp_Pnt at;
  gp_Vec tangent;
  curve.D1(t, at, tangent);
  if (tangent.Magnitude() <= 1.0e-12) {
    return std::nullopt;
  }
  tangent.Normalize();
  gp_Vec x = gp_Vec(normal_on_edge(f1, edge, relative)) + gp_Vec(normal_on_edge(f2, edge, relative));
  x -= tangent * x.Dot(tangent);
  if (x.Magnitude() <= 1.0e-9) {
    return std::nullopt;
  }
  x.Normalize();
  Station s;
  s.at = at;
  s.x = x;
  s.y = tangent.Crossed(x);
  return s;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1.0e-9, true);
  return std::abs(props.Mass());
}

// The images of a face of the split's input in its result.
std::vector<TopoDS_Shape> images(BRepAlgoAPI_Splitter& split, const TopoDS_Shape& face) {
  std::vector<TopoDS_Shape> out;
  if (split.IsDeleted(face)) {
    return out;
  }
  const ShapeList& modified = split.Modified(face);
  if (modified.IsEmpty()) {
    out.push_back(face);
  }
  for (const TopoDS_Shape& image : modified) {
    out.push_back(image);
  }
  return out;
}

class Roller {
public:
  Roller(const std::string& feature, const Shape& body, int edge, double radius, double contact, bool kernel_built)
      : m_feature(feature), m_body(body), m_solid(body.occt()), m_faces(body), m_e(edge), m_radius(radius),
        m_contact(contact), m_kernel_built(kernel_built), m_edge(TopoDS::Edge(body.edge(edge))) {}

  // The rounding with `narrow` the narrow face and `other` the edge's
  // other face; null where it does not apply.
  ShapePtr with(int narrow, int other) {
    m_consumed = {narrow};
    m_other = other;
    m_far = TopoDS_Edge();
    std::optional<int> next = beyond(narrow, true, &m_far);
    for (int depth = 0; next && depth < kMostBeyond; ++depth) {
      throw_if_cancelled();
      const int x = *next;
      const Support a = support_of(m_solid, TopoDS::Face(m_body.face(other)));
      const Support c = support_of(m_solid, TopoDS::Face(m_body.face(x)));
      if (std::optional<gp_Pnt> first = first_centre(a, c)) {
        // (The face stops the ball first only where the ball rolling on the
        // narrow face's far edge cuts into it.)
        bool found = false;
        const bool cuts = edge_ball_cuts(a, c, found);
        if (m_kernel_built ? !(found && cuts) : (found && !cuts)) {
          return nullptr;
        }
        return built(a, c, x, *first);
      }
      m_consumed.push_back(x);
      next = beyond(x, false);
    }
    return nullptr;
  }

private:
  bool consumed(int f) const { return std::find(m_consumed.begin(), m_consumed.end(), f) != m_consumed.end(); }

  // Whether the edge lies wholly nearer the picked edge than the rounding
  // reaches: at its ends, its middle and its quarters.
  bool within_contact(const TopoDS_Edge& side) const {
    const BRepAdaptor_Curve curve(side);
    for (int i = 0; i <= 4; ++i) {
      const double t = curve.FirstParameter() + 0.25 * i * (curve.LastParameter() - curve.FirstParameter());
      BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(curve.Value(t)).Vertex(), m_edge);
      if (!distance.IsDone() || distance.NbSolution() == 0 || !(distance.Value() < m_contact)) {
        return false;
      }
    }
    return true;
  }

  // The one face beyond face f: across each of its edges but the picked
  // one, its seams and those to the faces taken away already, all going on
  // tangentially into it (for the narrow face, each nearer the picked edge
  // than the rounding reaches). None where there is not exactly one, or
  // the face meets the edge's other face.
  std::optional<int> beyond(int f, bool narrow, TopoDS_Edge* far = nullptr) const {
    const TopoDS_Face& face = TopoDS::Face(m_body.face(f));
    int found = -1;
    int far_edges = 0;
    for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
      const TopoDS_Edge& side = TopoDS::Edge(ex.Current());
      if (side.IsSame(m_edge) || BRep_Tool::Degenerated(side)) {
        continue;
      }
      const int r = m_body.edge_index(side);
      if (r < 0) {
        return std::nullopt;
      }
      int b = -1;
      for (const int g : m_faces.at(r)) {
        b = g != f ? g : b;
      }
      if (b < 0) {
        continue; // a seam
      }
      if (consumed(b)) {
        continue;
      }
      if (b == m_other || (narrow && !within_contact(side)) ||
          !is_smooth(side, face, TopoDS::Face(m_body.face(b))) || (found >= 0 && found != b)) {
        return std::nullopt;
      }
      found = b;
      // (The far edge, where it is the only one: a ring's.)
      if (far != nullptr) {
        *far = ++far_edges == 1 ? side : TopoDS_Edge();
      }
    }
    if (found < 0) {
      return std::nullopt;
    }
    return found;
  }

  // Whether the ball rolling on the narrow face's one far edge in the first
  // section (touching the edge's other face from inside the material and
  // passing through the far edge's point there) cuts into face c, its centre
  // inside the body: then c stops the ball before it reaches the far edge.
  // `found` tells whether there is such a ball (Newton's method on the two
  // distances, from below the picked edge).
  bool edge_ball_cuts(const Support& a, const Support& c, bool& found) const {
    found = false;
    if (m_far.IsNull()) {
      return false;
    }
    const std::optional<Station> s = station_at(m_edge, TopoDS::Face(m_body.face(m_other)),
                                                TopoDS::Face(m_body.face(m_consumed.front())), relative_of(0));
    if (!s) {
      return false;
    }
    BRepExtrema_DistShapeShape on_far(BRepBuilderAPI_MakeVertex(s->at).Vertex(), m_far);
    if (!on_far.IsDone() || on_far.NbSolution() == 0) {
      return false;
    }
    const gp_Pnt p = on_far.PointOnShape2(1);
    const double tolerance = kCentreTolerance * std::max(1.0, m_radius);
    gp_Pnt centre = s->at.Translated(s->x * (-m_radius));
    bool converged = false;
    for (int i = 0; i < 100 && !converged; ++i) {
      gp_Pnt pa;
      gp_Vec na;
      if (!nearest(a, centre, pa, na)) {
        return false;
      }
      const gp_Vec to_centre(p, centre);
      const double dp = to_centre.Magnitude();
      if (dp <= 1.0e-12) {
        return false;
      }
      const gp_Vec np = to_centre / dp;
      const double fa = gp_Vec(pa, centre).Dot(na) - m_radius;
      const double fp = dp - m_radius;
      if (std::abs(fa) <= tolerance && std::abs(fp) <= tolerance) {
        converged = true;
        break;
      }
      const double j11 = na.Dot(s->x);
      const double j12 = na.Dot(s->y);
      const double j21 = np.Dot(s->x);
      const double j22 = np.Dot(s->y);
      const double det = j11 * j22 - j12 * j21;
      if (std::abs(det) < 1.0e-9) {
        return false;
      }
      double sx = (-fa * j22 + fp * j12) / det;
      double sy = (-fp * j11 + fa * j21) / det;
      const double step = std::hypot(sx, sy);
      if (step > m_radius) {
        sx *= m_radius / step;
        sy *= m_radius / step;
      }
      centre.Translate(s->x * sx + s->y * sy);
    }
    if (!converged) {
      return false;
    }
    BRepClass3d_SolidClassifier inside(m_solid, centre, 1.0e-7);
    if (inside.State() != TopAbs_IN) {
      return false;
    }
    found = true;
    // (Its distance from the face itself, not from the face's surface: on
    // the reported design the ball reaches the wall's face 0.3 deep at the
    // face's upper edge, while the surface's point nearest the centre lies
    // past that edge, under the earlier rounding.)
    BRepExtrema_DistShapeShape to_face(BRepBuilderAPI_MakeVertex(centre).Vertex(), c.face);
    return to_face.IsDone() && to_face.NbSolution() > 0 && to_face.Value() < m_radius - 1.0e-6;
  }

  // The ball's centre in the first section, where it rests on both faces;
  // none where it does not.
  std::optional<gp_Pnt> first_centre(const Support& a, const Support& c) const {
    const std::optional<Station> s =
        station_at(m_edge, TopoDS::Face(m_body.face(m_other)), TopoDS::Face(m_body.face(m_consumed.front())), relative_of(0));
    if (!s) {
      return std::nullopt;
    }
    for (const double k : {1.0, 2.0, 0.5, 3.0}) {
      const gp_Pnt guess = s->at.Translated(s->x * (-k * m_radius));
      const std::optional<gp_Pnt> centre = centre_in_section(a, c, m_radius, s->at, s->x, s->y, guess);
      if (centre && rests_on(a, c, *centre, m_solid)) {
        return centre;
      }
    }
    return std::nullopt;
  }

  ShapePtr built(const Support& a, const Support& c, int rest, const gp_Pnt& first) const {
    // The centres along the edge, each from the one before it (its place in
    // the section carried over).
    const TopoDS_Face& other = TopoDS::Face(m_body.face(m_other));
    const TopoDS_Face& narrow = TopoDS::Face(m_body.face(m_consumed.front()));
    Handle(NCollection_HArray1<gp_Pnt>) points = new NCollection_HArray1<gp_Pnt>(1, kStations);
    gp_Pnt centre = first;
    std::optional<Station> before;
    for (int i = 0; i < kStations; ++i) {
      throw_if_cancelled();
      const std::optional<Station> s = station_at(m_edge, other, narrow, relative_of(i));
      if (!s) {
        return nullptr;
      }
      gp_Pnt guess = centre;
      if (before) {
        const gp_Vec offset(before->at, centre);
        guess = s->at.Translated(s->x * offset.Dot(before->x) + s->y * offset.Dot(before->y));
      }
      const std::optional<gp_Pnt> found = centre_in_section(a, c, m_radius, s->at, s->x, s->y, guess);
      if (!found || !rests_on(a, c, *found, m_solid)) {
        return nullptr;
      }
      centre = *found;
      points->SetValue(i + 1, centre);
      before = s;
    }
    GeomAPI_Interpolate interpolate(points, true, 1.0e-9);
    interpolate.Perform();
    if (!interpolate.IsDone()) {
      return nullptr;
    }
    // (Direct initialisation: GCC 13 does not convert the B-spline's handle
    // in a copy-initialisation.)
    const Handle(Geom_Curve) spine(interpolate.Curve());
    const double v0 = spine->FirstParameter();
    const double v1 = spine->LastParameter();
    mitcad::brep::BlendSupport first_support;
    first_support.surface = a.surface;
    mitcad::brep::BlendSupport second_support;
    second_support.surface = c.surface;
    const Handle(Geom_Surface) blend =
        mitcad::brep::rolling_ball_surface(first_support, second_support, spine, m_radius, v0, v1, v0, v1);
    double u0 = 0.0;
    double u1 = 0.0;
    double b0 = 0.0;
    double b1 = 0.0;
    blend->Bounds(u0, u1, b0, b1);
    BRepBuilderAPI_MakeFace make(blend, 0.0, 1.0, b0, b1, 1.0e-7);
    if (!make.IsDone()) {
      return nullptr;
    }
    const TopoDS_Face rounding = make.Face();
    BRepLib::BuildCurves3d(rounding);
    // Its edges along the contacts: u = 0 on the other face, u = 1 on the
    // face it rests on.
    TopoDS_Edge on_other;
    TopoDS_Edge on_rest;
    for (TopExp_Explorer ex(rounding, TopAbs_EDGE); ex.More(); ex.Next()) {
      const TopoDS_Edge& e = TopoDS::Edge(ex.Current());
      double f = 0.0;
      double l = 0.0;
      const Handle(Geom2d_Curve) pcurve = BRep_Tool::CurveOnSurface(e, rounding, f, l);
      if (pcurve.IsNull()) {
        continue;
      }
      const gp_Pnt2d middle = pcurve->Value(0.5 * (f + l));
      if (std::abs(middle.X()) <= 1.0e-9) {
        on_other = e;
      } else if (std::abs(middle.X() - 1.0) <= 1.0e-9) {
        on_rest = e;
      }
    }
    if (on_other.IsNull() || on_rest.IsNull()) {
      return nullptr;
    }

    // The body with the two faces split at the contacts.
    BRepAlgoAPI_Splitter split;
    ShapeList arguments;
    arguments.Append(m_solid);
    ShapeList tools;
    tools.Append(on_other);
    tools.Append(on_rest);
    split.SetArguments(arguments);
    split.SetTools(tools);
    split.SetFuzzyValue(kSplitFuzz);
    split.SetNonDestructive(true);
    detail::build(split);
    if (!split.IsDone() || split.HasErrors()) {
      return nullptr;
    }
    TopoDS_Shape pieces;
    int solids = 0;
    for (TopExp_Explorer ex(split.Shape(), TopAbs_SOLID); ex.More(); ex.Next()) {
      pieces = ex.Current();
      ++solids;
    }
    if (solids != 1) {
      return nullptr;
    }
    ShapeMap barrier;
    for (const TopoDS_Shape& tool : {TopoDS_Shape(on_other), TopoDS_Shape(on_rest)}) {
      const ShapeList& modified = split.Modified(tool);
      if (modified.IsEmpty()) {
        barrier.Add(tool);
      }
      for (const TopoDS_Shape& piece : modified) {
        barrier.Add(piece);
      }
    }
    // The faces taken away: those reached from the narrow face without
    // crossing the contacts, which may only be pieces of the two faces and
    // the faces the ball rolled over.
    ShapeMap allowed;
    ShapeMap other_pieces;
    ShapeMap rest_pieces;
    for (const TopoDS_Shape& piece : images(split, m_body.face(m_other))) {
      allowed.Add(piece);
      other_pieces.Add(piece);
    }
    for (const TopoDS_Shape& piece : images(split, m_body.face(rest))) {
      allowed.Add(piece);
      rest_pieces.Add(piece);
    }
    for (const int f : m_consumed) {
      for (const TopoDS_Shape& piece : images(split, m_body.face(f))) {
        allowed.Add(piece);
      }
    }
    NCollection_IndexedDataMap<TopoDS_Shape, ShapeList, TopTools_ShapeMapHasher> faces_of;
    TopExp::MapShapesAndAncestors(pieces, TopAbs_EDGE, TopAbs_FACE, faces_of);
    ShapeMap removed;
    for (const TopoDS_Shape& start : images(split, m_body.face(m_consumed.front()))) {
      removed.Add(start);
    }
    for (int i = 1; i <= removed.Extent(); ++i) {
      for (TopExp_Explorer ex(removed(i), TopAbs_EDGE); ex.More(); ex.Next()) {
        if (barrier.Contains(ex.Current()) || !faces_of.Contains(ex.Current())) {
          continue;
        }
        for (const TopoDS_Shape& next : faces_of.FindFromKey(ex.Current())) {
          if (removed.Contains(next)) {
            continue;
          }
          if (!allowed.Contains(next)) {
            return nullptr; // the contacts do not close the region off
          }
          removed.Add(next);
        }
      }
    }
    int other_left = 0;
    int rest_left = 0;
    int other_gone = 0;
    int rest_gone = 0;
    for (int i = 1; i <= other_pieces.Extent(); ++i) {
      (removed.Contains(other_pieces(i)) ? other_gone : other_left) += 1;
    }
    for (int i = 1; i <= rest_pieces.Extent(); ++i) {
      (removed.Contains(rest_pieces(i)) ? rest_gone : rest_left) += 1;
    }
    for (const int f : m_consumed) {
      for (const TopoDS_Shape& piece : images(split, m_body.face(f))) {
        if (!removed.Contains(piece)) {
          return nullptr; // a face the ball rolled over is not taken away whole
        }
      }
    }
    if (other_gone == 0 || rest_gone == 0 || other_left == 0 || rest_left == 0) {
      return nullptr;
    }

    // The faces left and the rounding's face sewn into the solid.
    BRepBuilderAPI_Sewing sewing(kSewing);
    ShapeMap kept;
    for (TopExp_Explorer ex(pieces, TopAbs_FACE); ex.More(); ex.Next()) {
      if (!removed.Contains(ex.Current()) && kept.Add(ex.Current()) > 0) {
        sewing.Add(ex.Current());
      }
    }
    sewing.Add(rounding);
    detail::interruptible([&](const Message_ProgressRange& range) { sewing.Perform(range); });
    TopoDS_Shell shell;
    int shells = 0;
    for (TopExp_Explorer ex(sewing.SewedShape(), TopAbs_SHELL); ex.More(); ex.Next(), ++shells) {
      shell = TopoDS::Shell(ex.Current());
    }
    if (shells != 1 || !BRep_Tool::IsClosed(shell)) {
      return nullptr;
    }
    BRepBuilderAPI_MakeSolid solid_of(shell);
    if (!solid_of.IsDone()) {
      return nullptr;
    }
    TopoDS_Solid solid = solid_of.Solid();
    BRepLib::OrientClosedSolid(solid);
    if (!BRepCheck_Analyzer(solid).IsValid()) {
      return nullptr;
    }
    // A convex rounding takes material away: less volume, its face inside
    // the body.
    if (!(volume_of(solid) < volume_of(m_solid))) {
      return nullptr;
    }
    for (int i = 0; i < 8; ++i) {
      for (const double u : {0.25, 0.5, 0.75}) {
        const gp_Pnt p = blend->Value(u, b0 + (b1 - b0) * i / 8.0);
        BRepClass3d_SolidClassifier inside(m_solid, p, 1.0e-6);
        if (inside.State() == TopAbs_OUT) {
          return nullptr;
        }
      }
    }

    // Names: the faces left keep theirs (through the split and the
    // sewing), the rounding's is the edge's.
    FaceNamer namer(solid);
    const auto image = [&](const TopoDS_Shape& face) {
      return sewing.IsModified(face) ? sewing.Modified(face) : face;
    };
    for (int f = 0; f < m_body.face_count(); ++f) {
      for (const TopoDS_Shape& piece : images(split, m_body.face(f))) {
        if (removed.Contains(piece)) {
          continue;
        }
        for (const std::string& name : m_body.face_names(f)) {
          namer.add(image(piece), name);
        }
      }
    }
    namer.add(image(rounding), face_name(m_feature, "fillet", m_body.edge_name(m_e)));
    namer.finish();
    return namer.shape();
  }

  const std::string& m_feature;
  const Shape& m_body;
  const TopoDS_Shape& m_solid;
  const EdgeFaces m_faces;
  const int m_e;
  const double m_radius;
  const double m_contact;
  const bool m_kernel_built;
  const TopoDS_Edge m_edge;
  TopoDS_Edge m_far;
  std::vector<int> m_consumed;
  int m_other = -1;
};

} // namespace

ShapePtr rolled_past_tangent_faces(const std::string& feature, const Shape& input, const std::vector<int>& owner,
                                   double radius, double contact, bool kernel_built) {
  if (!(radius > 0.0) || !(contact > 0.0)) {
    return nullptr;
  }
  throw_if_cancelled();
  try {
    OCC_CATCH_SIGNALS
    // (One closed edge, told on the input before it is copied: this runs
    // after every rounding the kernel builds.)
    int e = -1;
    for (int i = 0; i < input.edge_count() && i < static_cast<int>(owner.size()); ++i) {
      if (owner[static_cast<std::size_t>(i)] < 0) {
        continue;
      }
      if (e >= 0) {
        return nullptr; // only one edge
      }
      e = i;
    }
    if (e < 0) {
      return nullptr;
    }
    {
      TopoDS_Vertex first;
      TopoDS_Vertex last;
      TopExp::Vertices(TopoDS::Edge(input.edge(e)), first, last);
      if (BRep_Tool::Degenerated(TopoDS::Edge(input.edge(e))) || first.IsNull() || !first.IsSame(last)) {
        return nullptr; // only a closed edge
      }
    }
    const ShapePtr copy = working_copy(input);
    const Shape& body = *copy;
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    const std::vector<int> pair = faces_at_edge(body, e);
    if (pair.size() != 2 || pair[0] == pair[1] ||
        ChFi3d::DefineConnectType(edge, TopoDS::Face(body.face(pair[0])), TopoDS::Face(body.face(pair[1])), 1.0e-4,
                                  false) != ChFiDS_Convex) {
      return nullptr;
    }
    Roller roller(feature, body, e, radius, contact, kernel_built);
    for (std::size_t k = 0; k < 2; ++k) {
      if (ShapePtr rolled = roller.with(pair[k], pair[1 - k])) {
        return rolled;
      }
    }
    return nullptr;
  } catch (const Cancelled&) {
    throw;
  } catch (const std::bad_alloc&) {
    throw;
  } catch (...) {
    return nullptr;
  }
}

} // namespace mitcad::geometry::detail
