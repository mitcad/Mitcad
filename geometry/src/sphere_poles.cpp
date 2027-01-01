// SPDX-License-Identifier: MIT
#include "sphere_poles.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElSLib.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomProjLib.hxx>
#include <Geom_Curve.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_HSequence.hxx>
#include <NCollection_Map.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_FreeBounds.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeFix_Edge.hxx>
#include <ShapeFix_Face.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "history.hpp"

namespace mitcad::geometry::detail {

namespace {

constexpr double kHalfTurn = 3.14159265358979323846;

// How far the turned sphere's seam and poles must lie off the face, in
// radii: a twentieth (about three degrees), so that the kernel's offset of
// the face, which extends the face past its edges before trimming it,
// stays off them too.
constexpr double kClearance = 0.05;

// Samples along each parameter of a face, and along each edge, for its
// middle direction seen from the centre.
constexpr int kSamples = 9;

// Turns of the new axis about the face's middle direction tried (over half
// a turn: the axis and its opposite give the same seam).
constexpr int kAxisTurns = 8;

// How much the rebuilt face's area may differ from the face's, relative.
constexpr double kSameArea = 1.0e-6;

// The sphere a face lies on, in global coordinates; null for another face.
occ::handle<Geom_SphericalSurface> sphere_of(const TopoDS_Face& face) {
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
          occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  return occ::down_cast<Geom_SphericalSurface>(surface);
}

// Whether the face holds a pole (a degenerate edge) or a seam edge.
bool holds_pole_or_seam(const TopoDS_Face& face) {
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face)) {
      return true;
    }
  }
  return false;
}

// The direction from the centre to the face's middle: the mean of the
// directions to points inside it and on its edges. Empty where they cancel
// out (a face round the whole sphere).
std::optional<gp_Dir> middle_direction(const TopoDS_Face& face, const gp_Pnt& centre) {
  gp_Vec sum(0.0, 0.0, 0.0);
  const auto add = [&](const gp_Pnt& p) {
    const gp_Vec to(centre, p);
    if (to.Magnitude() > Precision::Confusion()) {
      sum += to.Normalized();
    }
  };
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  for (int i = 0; i < kSamples; ++i) {
    for (int j = 0; j < kSamples; ++j) {
      const gp_Pnt2d uv(u0 + (u1 - u0) * (i + 0.5) / kSamples, v0 + (v1 - v0) * (j + 0.5) / kSamples);
      BRepClass_FaceClassifier inside(face, uv, Precision::Confusion());
      if (inside.State() == TopAbs_IN) {
        add(surface->Value(uv.X(), uv.Y()));
      }
    }
  }
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    for (int k = 0; k <= kSamples; ++k) {
      add(curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / kSamples));
    }
  }
  if (sum.Magnitude() <= Precision::Confusion()) {
    return std::nullopt;
  }
  return gp_Dir(sum);
}

// The sphere `sphere` turned so that its seam and poles lie as far off the
// face as the turns tried give, at least kClearance radii; with the old
// sphere's handedness, so that its normal points the same way. Null where
// no turn clears the face.
occ::handle<Geom_SphericalSurface> turned_off(const TopoDS_Face& face,
                                               const occ::handle<Geom_SphericalSurface>& sphere) {
  const gp_Pnt centre = sphere->Location();
  const double radius = sphere->Radius();
  const std::optional<gp_Dir> middle = middle_direction(face, centre);
  if (!middle) {
    return nullptr;
  }
  // The seam is the half meridian through the face's opposite point, the
  // poles a quarter turn from the face's middle.
  gp_Vec across = gp_Vec(*middle).Crossed(gp_Vec(sphere->Position().Direction()));
  if (across.Magnitude() < 1.0e-3) {
    across = gp_Vec(*middle).Crossed(gp_Vec(sphere->Position().XDirection()));
  }
  const gp_Dir first(across);
  const gp_Dir second = middle->Crossed(first);
  const gp_Dir away = middle->Reversed();
  double best = kClearance * radius;
  occ::handle<Geom_SphericalSurface> out;
  for (int k = 0; k < kAxisTurns; ++k) {
    const double angle = kHalfTurn * k / kAxisTurns;
    const gp_Dir axis(gp_Vec(first) * std::cos(angle) + gp_Vec(second) * std::sin(angle));
    const GC_MakeArcOfCircle seam(centre.Translated(gp_Vec(axis) * radius), centre.Translated(gp_Vec(away) * radius),
                                  centre.Translated(gp_Vec(axis) * -radius));
    if (!seam.IsDone()) {
      continue;
    }
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeEdge(seam.Value()).Edge(), face);
    if (!distance.IsDone() || distance.NbSolution() == 0 || distance.Value() <= best) {
      continue;
    }
    gp_Ax3 frame(centre, axis, away);
    if (!sphere->Position().Direct()) {
      frame.YReverse();
    }
    out = new Geom_SphericalSurface(frame, radius);
    best = distance.Value();
  }
  return out;
}

double area_of(const TopoDS_Face& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// The face rebuilt on `turned` from its edges other than its seams and
// poles, every one of them kept as it is (with a curve on the new surface
// added); empty where it does not rebuild valid with the same area.
std::optional<TopoDS_Face> rebuilt_on(const TopoDS_Face& face, const occ::handle<Geom_SphericalSurface>& turned) {
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  const occ::handle<NCollection_HSequence<TopoDS_Shape>> edges = new NCollection_HSequence<TopoDS_Shape>;
  std::vector<TopoDS_Edge> boundary;
  for (TopExp_Explorer it(forward, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (!BRep_Tool::Degenerated(edge) && !BRep_Tool::IsClosed(edge, forward)) {
      edges->Append(edge);
      boundary.push_back(edge);
    }
  }
  if (boundary.empty()) {
    return std::nullopt;
  }
  const occ::handle<NCollection_HSequence<TopoDS_Shape>> wires =
      ShapeAnalysis_FreeBounds::ConnectEdgesToWires(edges, Precision::Confusion(), true);
  if (wires.IsNull() || wires->IsEmpty()) {
    return std::nullopt;
  }
  // (The wires' side is set by healing below, once the edges have curves
  // on the turned sphere.)
  BRepBuilderAPI_MakeFace make(turned, TopoDS::Wire(wires->Value(1)), false);
  for (int w = 2; w <= wires->Length(); ++w) {
    make.Add(TopoDS::Wire(wires->Value(w)));
  }
  if (!make.IsDone()) {
    return std::nullopt;
  }
  // Shape healing adds the edges' curves on the turned sphere and orients
  // the wires round the face (the side without the seam and poles).
  ShapeFix_Face fix(make.Face());
  fix.FixOrientationMode() = 1;
  fix.Perform();
  TopoDS_Face rebuilt = fix.Face();
  // The same edges, no others: no seam, no pole, none split.
  std::size_t count = 0;
  for (TopExp_Explorer it(rebuilt, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, rebuilt)) {
      return std::nullopt;
    }
    bool kept = false;
    for (const TopoDS_Edge& old : boundary) {
      kept = kept || old.IsSame(edge);
    }
    if (!kept) {
      return std::nullopt;
    }
    ++count;
  }
  if (count != boundary.size() || !BRepCheck_Analyzer(rebuilt, true).IsValid()) {
    return std::nullopt;
  }
  const double area = area_of(forward);
  if (std::abs(area_of(rebuilt) - area) > kSameArea * std::max(1.0, area)) {
    return std::nullopt;
  }
  rebuilt.Orientation(TopAbs_FORWARD);
  return rebuilt;
}

// The image of `shape` through `history`: what it was modified into (its
// first image), or itself.
TopoDS_Shape image_through(const occ::handle<BRepTools_History>& history, const TopoDS_Shape& shape) {
  if (history.IsNull()) {
    return shape;
  }
  const NCollection_List<TopoDS_Shape>& modified = history->Modified(shape);
  return modified.IsEmpty() ? shape : modified.First();
}

// `own` (a working copy) with the faces `reshape` replaces: valid, its
// faces in their order with their names, the edges that met only at a
// vertex of `freed` (those the old seams and poles left) joined again.
// Null where that is not valid or the faces come in another order.
ShapePtr with_faces_replaced(const Shape& own, const occ::handle<ShapeBuild_ReShape>& reshape,
                             const NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& freed) {
  const TopoDS_Shape reshaped = reshape->Apply(own.occt());
  if (reshaped.IsNull() || !BRepCheck_Analyzer(reshaped, true, true).IsValid()) {
    return nullptr;
  }
  // The cut edge split where the seam ended on it, joined again: only
  // at the vertices the seams and poles left, every other one kept.
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> keep;
  for (TopExp_Explorer it(reshaped, TopAbs_VERTEX); it.More(); it.Next()) {
    if (!freed.Contains(it.Current())) {
      keep.Add(it.Current());
    }
  }
  // The faces in their order with their names (the callers' face indices
  // stay valid); null where the shape has them in another order.
  const auto named_shape = [&](const TopoDS_Shape& result, const occ::handle<BRepTools_History>& joined) {
    std::vector<Shape::NamedFace> named;
    named.reserve(static_cast<std::size_t>(own.face_count()));
    for (int f = 0; f < own.face_count(); ++f) {
      const TopoDS_Shape image = reshape->Value(own.face(f));
      named.push_back({image_through(joined, image), own.face_names(f)});
    }
    ShapePtr out = std::make_shared<Shape>(result, named);
    if (out->face_count() != own.face_count()) {
      return ShapePtr();
    }
    for (int f = 0; f < own.face_count(); ++f) {
      if (!out->face(f).IsSame(named[static_cast<std::size_t>(f)].face) ||
          out->face_names(f) != own.face_names(f)) {
        return ShapePtr();
      }
    }
    out->set_unified(own.unified());
    out->copy_notes(own);
    return out;
  };
  ShapeUpgrade_UnifySameDomain unify(reshaped, true, false, false);
  unify.KeepShapes(keep);
  unify.SetSafeInputMode(true);
  unify.AllowInternalEdges(false);
  unify.Build();
  if (!unify.Shape().IsNull() && !unify.History().IsNull() &&
      BRepCheck_Analyzer(unify.Shape(), true, true).IsValid()) {
    if (ShapePtr out = named_shape(unify.Shape(), unify.History())) {
      return out;
    }
  }
  return named_shape(reshaped, occ::handle<BRepTools_History>());
}

// The vertices of the face's seams and poles, added to `freed`.
void free_seam_vertices(const TopoDS_Face& face, NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& freed) {
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face)) {
      for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
        freed.Add(v.Current());
      }
    }
  }
}

// --- Coincident spheres on one axis (mitcad#7156) ---

// Two spheres are one to the kernel's boolean where their centres and radii
// agree within this (mm).
constexpr double kOneSphere = 1.0e-7;

// Two directions are one within this angle.
constexpr double kOneDirection = 1.0e-9;

// Common axes tried: this many directions spread over half a sphere beside
// the coordinate axes, each with this many places of the seam round it.
constexpr int kAxes = 61;
constexpr int kSeamPlaces = 24;

// How many of the common axes, the farthest off the edges first, are looked
// at for one whose seam lies inside every face.
constexpr std::size_t kAxesLookedAt = 32;

// How much the area of a face rebuilt from its own edges may differ from
// the face's, relative: the two are measured on other parameters.
constexpr double kSameSide = 1.0e-3;

// Points along an edge on the sphere, and along a seam.
constexpr int kEdgePoints = 32;
constexpr int kSeamPoints = 9;

// Whether the face lies on a sphere, without a copy of its surface where the
// face is placed (every face of every boolean is asked).
bool on_sphere(const TopoDS_Face& face) {
  TopLoc_Location place;
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, place);
  if (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
          occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  return !surface.IsNull() && surface->IsKind(STANDARD_TYPE(Geom_SphericalSurface));
}

// A face on a sphere among the shapes of one boolean.
struct SphereFace {
  std::size_t shape = 0;
  int index = 0;
  TopoDS_Face face;
  gp_Sphere sphere;
  bool closes = false; // holds a pole or a piece of its seam
};

// A half great circle from pole to pole: the axis and the direction from the
// centre to its middle.
struct SeamPlace {
  gp_Dir axis;
  gp_Dir middle;
};

// Whether the two frames put the seam on the same half circle.
bool one_seam(const gp_Ax3& a, const gp_Ax3& b) {
  return a.Direction().IsParallel(b.Direction(), kOneDirection) &&
         a.XDirection().IsEqual(b.XDirection(), kOneDirection);
}

// Whether the point of the face's sphere lies inside the face.
bool inside_face(const SphereFace& on, const gp_Pnt& point) {
  double u = 0.0;
  double v = 0.0;
  ElSLib::Parameters(on.sphere, point, u, v);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(on.face, u0, u1, v0, v1);
  for (const double turn : {-2.0 * kHalfTurn, 0.0, 2.0 * kHalfTurn}) {
    if (u + turn < u0 || u + turn > u1) {
      continue;
    }
    BRepClass_FaceClassifier inside(on.face, gp_Pnt2d(u + turn, v), Precision::Confusion());
    if (inside.State() == TopAbs_IN) {
      return true;
    }
  }
  return false;
}

// Whether a seam of `a` runs inside `b` along another line than b's own.
bool seam_runs_inside(const SphereFace& a, const SphereFace& b) {
  if (!a.closes || (b.closes && one_seam(a.sphere.Position(), b.sphere.Position()))) {
    return false;
  }
  for (TopExp_Explorer it(a.face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge) || !BRep_Tool::IsClosed(edge, a.face)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    for (int k = 1; k <= kSeamPoints; ++k) {
      const double t = static_cast<double>(k) / (kSeamPoints + 1);
      if (inside_face(b, curve.Value(curve.FirstParameter() +
                                     (curve.LastParameter() - curve.FirstParameter()) * t))) {
        return true;
      }
    }
  }
  return false;
}

// The directions from the centre to points of the faces' edges other than
// their seams and poles.
std::vector<gp_Vec> edge_directions(const std::vector<SphereFace>& faces) {
  std::vector<gp_Vec> out;
  for (const SphereFace& on : faces) {
    for (TopExp_Explorer it(on.face, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, on.face)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      for (int k = 0; k <= kEdgePoints; ++k) {
        const gp_Vec to(on.sphere.Location(),
                        curve.Value(curve.FirstParameter() +
                                    (curve.LastParameter() - curve.FirstParameter()) * k / kEdgePoints));
        if (to.Magnitude() > Precision::Confusion()) {
          out.push_back(to.Normalized());
        }
      }
    }
  }
  return out;
}

// How far (radians) the seam lies from the nearest of the directions; half a
// turn where there is none.
double clearance_of(const SeamPlace& seam, const std::vector<gp_Vec>& directions) {
  const gp_Vec axis(seam.axis);
  const gp_Vec middle(seam.middle);
  const gp_Vec normal = axis.Crossed(middle);
  double least = kHalfTurn;
  for (const gp_Vec& to : directions) {
    const double distance = to.Dot(middle) >= 0.0 ? std::asin(std::min(1.0, std::abs(to.Dot(normal))))
                                                  : std::acos(std::min(1.0, std::abs(to.Dot(axis))));
    least = std::min(least, distance);
  }
  return least;
}

// Whether the whole seam lies inside the face, given that no edge of it
// comes near the seam: its middle and two points beside the poles do.
bool holds_seam(const SphereFace& on, const SeamPlace& seam) {
  const gp_Vec axis(seam.axis);
  const gp_Vec middle(seam.middle);
  for (const double angle : {-0.45 * kHalfTurn, 0.0, 0.45 * kHalfTurn}) {
    const gp_Vec to = middle * std::cos(angle) + axis * std::sin(angle);
    if (inside_face(on, on.sphere.Location().Translated(to * on.sphere.Radius()))) {
      return true;
    }
  }
  return false;
}

// The common place of the seam for the faces that hold a pole or a piece of
// a seam (`closing`) among `faces`, all on one sphere: inside every one of
// them and at least kClearance off every edge.
std::optional<SeamPlace> common_seam(const std::vector<SphereFace>& faces, const std::vector<SphereFace>& closing) {
  const std::vector<gp_Vec> directions = edge_directions(faces);
  const auto fits = [&closing](const SeamPlace& seam) {
    return std::all_of(closing.begin(), closing.end(), [&seam](const SphereFace& on) {
      return one_seam(on.sphere.Position(), gp_Ax3(on.sphere.Location(), seam.axis, seam.middle)) ||
             holds_seam(on, seam);
    });
  };
  std::vector<gp_Dir> axes{gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)};
  const double golden = kHalfTurn * (3.0 - std::sqrt(5.0));
  for (int k = 0; k < kAxes; ++k) {
    const double z = (k + 0.5) / kAxes;
    const double across = std::sqrt(1.0 - z * z);
    axes.emplace_back(across * std::cos(golden * k), across * std::sin(golden * k), z);
  }
  std::vector<std::pair<double, SeamPlace>> places;
  for (const gp_Dir& axis : axes) {
    const gp_Ax3 frame(gp_Pnt(0.0, 0.0, 0.0), axis);
    const gp_Vec x(frame.XDirection());
    const gp_Vec y(frame.YDirection());
    for (int k = 0; k < kSeamPlaces; ++k) {
      const double angle = 2.0 * kHalfTurn * k / kSeamPlaces;
      const SeamPlace seam{axis, gp_Dir(x * std::cos(angle) + y * std::sin(angle))};
      const double clear = clearance_of(seam, directions);
      if (clear >= kClearance) {
        places.emplace_back(clear, seam);
      }
    }
  }
  // (Places as far off as each other keep their order, the last digits
  // aside, so that every platform takes the same one.)
  std::stable_sort(places.begin(), places.end(), [](const auto& a, const auto& b) {
    return std::floor(a.first * 1.0e6 + 0.5) > std::floor(b.first * 1.0e6 + 0.5);
  });
  std::optional<SeamPlace> best;
  double best_clear = 0.0;
  for (std::size_t k = 0; k < places.size() && k < kAxesLookedAt && !best; ++k) {
    if (fits(places[k].second)) {
      best = places[k].second;
      best_clear = places[k].first;
    }
  }
  // A face's own, where it is about as good.
  for (const SphereFace& on : closing) {
    const SeamPlace own{on.sphere.Position().Direction(), on.sphere.Position().XDirection()};
    const double clear = clearance_of(own, directions);
    if (clear >= kClearance && clear >= 0.5 * best_clear && fits(own)) {
      return own;
    }
  }
  return best;
}

// The boundary edges of a forward face as closed loops, each edge running
// from the end of the one before it; none where they do not close so (a
// vertex two loops share).
std::optional<std::vector<std::vector<TopoDS_Edge>>> closed_loops(std::vector<TopoDS_Edge> edges) {
  std::vector<std::vector<TopoDS_Edge>> loops;
  while (!edges.empty()) {
    std::vector<TopoDS_Edge> loop{edges.back()};
    edges.pop_back();
    const TopoDS_Vertex start = TopExp::FirstVertex(loop.front(), true);
    TopoDS_Vertex at = TopExp::LastVertex(loop.front(), true);
    if (start.IsNull() || at.IsNull()) {
      return std::nullopt;
    }
    while (!at.IsSame(start)) {
      std::size_t next = edges.size();
      for (std::size_t k = 0; k < edges.size(); ++k) {
        if (TopExp::FirstVertex(edges[k], true).IsSame(at)) {
          if (next != edges.size()) {
            return std::nullopt;
          }
          next = k;
        }
      }
      if (next == edges.size()) {
        return std::nullopt;
      }
      loop.push_back(edges[next]);
      edges.erase(edges.begin() + static_cast<std::ptrdiff_t>(next));
      at = TopExp::LastVertex(loop.back(), true);
      if (at.IsNull()) {
        return std::nullopt;
      }
    }
    loops.push_back(std::move(loop));
  }
  return loops;
}

// The face (of a working copy) rebuilt on its sphere with the seam at
// `seam`, which lies inside it: the whole sphere's outline, seam and poles,
// and the face's other edges as holes in it, every one kept as it is with a
// curve on the turned sphere added. Empty where it does not rebuild valid
// with the same area.
std::optional<TopoDS_Face> rebuilt_round(const TopoDS_Face& face, const SeamPlace& seam) {
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  const occ::handle<Geom_SphericalSurface> sphere = sphere_of(forward);
  if (sphere.IsNull()) {
    return std::nullopt;
  }
  // (The old sphere's handedness, so that its normal points the same way
  // and the edges run round the face as they did.)
  gp_Ax3 frame(sphere->Location(), seam.axis, seam.middle);
  if (!sphere->Position().Direct()) {
    frame.YReverse();
  }
  const occ::handle<Geom_SphericalSurface> turned = new Geom_SphericalSurface(frame, sphere->Radius());
  std::vector<TopoDS_Edge> boundary;
  for (TopExp_Explorer it(forward, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, forward)) {
      continue;
    }
    if (edge.Orientation() != TopAbs_FORWARD && edge.Orientation() != TopAbs_REVERSED) {
      return std::nullopt;
    }
    boundary.push_back(edge);
  }
  const std::optional<std::vector<std::vector<TopoDS_Edge>>> loops = closed_loops(boundary);
  if (!loops) {
    return std::nullopt;
  }
  BRepBuilderAPI_MakeFace whole(turned, Precision::Confusion());
  if (!whole.IsDone()) {
    return std::nullopt;
  }
  TopoDS_Face made = whole.Face();
  BRep_Builder builder;
  if (!loops->empty()) {
    builder.NaturalRestriction(made, false);
  }
  ShapeFix_Edge fix;
  for (const std::vector<TopoDS_Edge>& loop : *loops) {
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    for (const TopoDS_Edge& edge : loop) {
      const TopoDS_Edge base = TopoDS::Edge(edge.Oriented(TopAbs_FORWARD));
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(base, first, last);
      if (curve.IsNull()) {
        return std::nullopt;
      }
      // (Not healing's projection, which goes through 23 points whatever
      // lies between them: this one approximates within the tolerance.)
      double reached = Precision::Confusion();
      occ::handle<Geom2d_Curve> pcurve = GeomProjLib::Curve2d(curve, first, last, turned, reached);
      if (pcurve.IsNull()) {
        return std::nullopt;
      }
      // The edge does not cross the seam: its curve lies within one turn,
      // moved to the one the face's outline spans.
      const double u = pcurve->Value(0.5 * (first + last)).X();
      const double turns = std::floor(u / (2.0 * kHalfTurn));
      if (turns != 0.0) {
        pcurve = occ::down_cast<Geom2d_Curve>(pcurve->Translated(gp_Vec2d(-turns * 2.0 * kHalfTurn, 0.0)));
      }
      builder.UpdateEdge(base, pcurve, made, BRep_Tool::Tolerance(base));
      fix.FixSameParameter(base, made);
      fix.FixVertexTolerance(base, made);
      builder.Add(wire, edge);
    }
    wire.Closed(true);
    builder.Add(made, wire);
  }
  if (!BRepCheck_Analyzer(made, true).IsValid()) {
    return std::nullopt;
  }
  // (The edges are the face's own: the area tells only whether they bound
  // the same side of it.)
  const double area = area_of(forward);
  if (std::abs(area_of(made) - area) > kSameSide * area) {
    return std::nullopt;
  }
  return made;
}

// --- A ball's poles away from the other bodies (mitcad#8039) ---

// A surface of another body that comes this near a pole (in radii) without
// going through it passes beside the pole. The section curves were off with
// the surface 1e-6 to 1e-3 radii from the pole; ten times the farthest.
constexpr double kBesidePole = 0.01;

// The new axes looked at: this many square to the old axis, spread over half
// a turn, and as many leaning halfway to it, spread over a whole one; and
// the places of the seam round each.
constexpr int kBallAxes = 8;
constexpr int kBallSeams = 8;

// How many of the axes, those whose poles lie farthest off the other bodies
// first, have their seams looked at.
constexpr std::size_t kBallAxesLookedAt = 6;

// The poles in the face.
std::vector<gp_Pnt> poles_of(const TopoDS_Face& face) {
  std::vector<gp_Pnt> out;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (!BRep_Tool::Degenerated(edge)) {
      continue;
    }
    if (const TopoDS_Vertex vertex = TopExp::FirstVertex(edge); !vertex.IsNull()) {
      out.push_back(BRep_Tool::Pnt(vertex));
    }
  }
  return out;
}

// Whether the kernel follows the section of the sphere and the face's surface
// point by point: not a plane or another sphere, nor a surface round an axis
// through the centre, whose sections are circles.
bool section_is_walked(const TopoDS_Face& face, const gp_Pnt& centre) {
  TopLoc_Location place;
  if (BRep_Tool::Surface(face, place).IsNull()) {
    return false;
  }
  const BRepAdaptor_Surface surface(face, false);
  const auto round_centre = [&centre](const gp_Ax1& axis) { return gp_Lin(axis).Distance(centre) <= kOneSphere; };
  switch (surface.GetType()) {
  case GeomAbs_Plane:
  case GeomAbs_Sphere:
    return false;
  case GeomAbs_Cylinder:
    return !round_centre(surface.Cylinder().Axis());
  case GeomAbs_Cone:
    return !round_centre(surface.Cone().Axis());
  case GeomAbs_Torus:
    return !round_centre(surface.Torus().Axis());
  case GeomAbs_SurfaceOfRevolution:
    return !round_centre(surface.AxeOfRevolution());
  default:
    return true;
  }
}

// The distance between the two shapes; none where the kernel finds none.
std::optional<double> distance_between(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepExtrema_DistShapeShape distance(a, b);
  if (!distance.IsDone() || distance.NbSolution() == 0) {
    return std::nullopt;
  }
  return distance.Value();
}

TopoDS_Shape vertex_at(const gp_Pnt& point) { return BRepBuilderAPI_MakeVertex(point).Vertex(); }

// Whether a face of the body, whose box is `body_box`, passes beside one of
// the sphere's poles.
bool passes_beside(const Shape& body, const Bnd_Box& body_box, const std::vector<gp_Pnt>& poles,
                   const gp_Sphere& sphere) {
  const double margin = kBesidePole * sphere.Radius();
  const auto reaches = [margin](Bnd_Box box, const gp_Pnt& pole) {
    if (box.IsVoid()) {
      return false;
    }
    box.Enlarge(margin);
    return !box.IsOut(pole);
  };
  std::vector<gp_Pnt> within;
  for (const gp_Pnt& pole : poles) {
    if (reaches(body_box, pole)) {
      within.push_back(pole);
    }
  }
  if (within.empty()) {
    return false;
  }
  for (int f = 0; f < body.face_count(); ++f) {
    const TopoDS_Face& face = body.face(f);
    if (!section_is_walked(face, sphere.Location())) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::Add(face, box);
    for (const gp_Pnt& pole : within) {
      if (!reaches(box, pole)) {
        continue;
      }
      const std::optional<double> distance = distance_between(vertex_at(pole), face);
      if (distance && *distance > Precision::Confusion() && *distance < margin) {
        return true;
      }
    }
  }
  return false;
}

// The place for the sphere's seam from which the other bodies' faces
// (`others`) are farthest: both poles at least kClearance radii off them, the
// seam inside the sphere's face and kClearance off its edges
// (`edges`, their directions from the centre). The places are given by the
// sphere's own frame, so that a design turned as a whole gets the same ones.
std::optional<SeamPlace> seam_away_from(const SphereFace& on, const TopoDS_Shape& others,
                                        const std::vector<gp_Vec>& edges) {
  const gp_Pnt centre = on.sphere.Location();
  const double radius = on.sphere.Radius();
  const gp_Vec z(on.sphere.Position().Direction());
  const gp_Vec x(on.sphere.Position().XDirection());
  const gp_Vec y = z.Crossed(x);
  // (Alike to the last digits is alike: every platform takes the same one.)
  const auto rounded = [radius](double distance) { return std::floor(distance / radius * 1.0e6 + 0.5); };
  std::vector<std::pair<double, gp_Dir>> axes;
  for (const bool leaning : {false, true}) {
    for (int k = 0; k < kBallAxes; ++k) {
      const double angle = (leaning ? 2.0 : 1.0) * kHalfTurn * k / kBallAxes;
      gp_Vec axis = x * std::cos(angle) + y * std::sin(angle);
      if (leaning) {
        axis += z;
      }
      const gp_Dir direction(axis);
      double least = 2.0 * radius;
      for (const double side : {-radius, radius}) {
        const gp_Pnt pole = centre.Translated(gp_Vec(direction) * side);
        least = std::min(least, distance_between(vertex_at(pole), others).value_or(0.0));
      }
      if (least >= kClearance * radius) {
        axes.emplace_back(rounded(least), direction);
      }
    }
  }
  std::stable_sort(axes.begin(), axes.end(), [](const auto& a, const auto& b) { return a.first > b.first; });
  std::optional<SeamPlace> best;
  double farthest = 0.0;
  for (std::size_t a = 0; a < axes.size() && a < kBallAxesLookedAt; ++a) {
    const gp_Dir& axis = axes[a].second;
    const gp_Dir across(z.Crossed(gp_Vec(axis)));
    const gp_Dir along = axis.Crossed(across);
    for (int k = 0; k < kBallSeams; ++k) {
      const double angle = 2.0 * kHalfTurn * k / kBallSeams;
      const SeamPlace seam{axis, gp_Dir(gp_Vec(across) * std::cos(angle) + gp_Vec(along) * std::sin(angle))};
      if (clearance_of(seam, edges) < kClearance || !holds_seam(on, seam)) {
        continue;
      }
      const gp_Pnt middle = centre.Translated(gp_Vec(seam.middle) * radius);
      const GC_MakeArcOfCircle arc(centre.Translated(gp_Vec(axis) * radius), middle,
                                   centre.Translated(gp_Vec(axis) * -radius));
      if (!arc.IsDone()) {
        continue;
      }
      // The whole seam first; where its poles are what is nearest, or every
      // seam crosses the other bodies, its middle.
      const std::optional<double> whole = distance_between(BRepBuilderAPI_MakeEdge(arc.Value()).Edge(), others);
      const std::optional<double> half = distance_between(vertex_at(middle), others);
      if (!whole || !half) {
        continue;
      }
      if (const double distance = rounded(*whole + *half) + 1.0; distance > farthest) {
        farthest = distance;
        best = seam;
      }
    }
  }
  return best;
}

// A whole ball made anew with its seam at `seam`, its face's names and the
// body's notes kept; null where the body is no such ball.
ShapePtr ball_made_anew(const Shape& body, const SphereFace& on, const SeamPlace& seam) {
  if (body.face_count() != 1 || !TopExp_Explorer(body.occt(), TopAbs_SOLID).More()) {
    return nullptr;
  }
  const TopoDS_Shape made =
      BRepPrimAPI_MakeSphere(gp_Ax2(on.sphere.Location(), seam.axis, seam.middle), on.sphere.Radius()).Shape();
  GProp_GProps before;
  GProp_GProps after;
  BRepGProp::VolumeProperties(body.occt(), before);
  BRepGProp::VolumeProperties(made, after);
  if (std::abs(after.Mass() - before.Mass()) > kSameArea * after.Mass() || !BRepCheck_Analyzer(made).IsValid()) {
    return nullptr;
  }
  const TopExp_Explorer face(made, TopAbs_FACE);
  ShapePtr out =
      std::make_shared<Shape>(made, std::vector<Shape::NamedFace>{{face.Current(), body.face_names(0)}});
  out->set_unified(body.unified());
  out->copy_notes(body);
  return out;
}

} // namespace

ShapePtr spheres_turned_off_poles(const Shape& body) {
  bool any = false;
  for (int f = 0; f < body.face_count() && !any; ++f) {
    const TopoDS_Face& face = body.face(f);
    any = !sphere_of(face).IsNull() && holds_pole_or_seam(face);
  }
  if (!any) {
    return nullptr;
  }
  // The faces are rebuilt on a copy: shape healing adds curves to the edges.
  const ShapePtr copy = working_copy(body);
  const Shape& own = *copy;
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<ShapeBuild_ReShape> reshape = new ShapeBuild_ReShape;
    // The vertices only the seams and poles left had: where the seam ended
    // on a cut edge, which was split there.
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> freed;
    int turned = 0;
    for (int f = 0; f < own.face_count(); ++f) {
      const TopoDS_Face& face = own.face(f);
      const occ::handle<Geom_SphericalSurface> sphere = sphere_of(face);
      if (sphere.IsNull() || !holds_pole_or_seam(face)) {
        continue;
      }
      const occ::handle<Geom_SphericalSurface> moved = turned_off(face, sphere);
      if (moved.IsNull()) {
        continue;
      }
      const std::optional<TopoDS_Face> rebuilt = rebuilt_on(face, moved);
      if (!rebuilt) {
        continue;
      }
      free_seam_vertices(face, freed);
      reshape->Replace(face.Oriented(TopAbs_FORWARD), *rebuilt);
      ++turned;
    }
    if (turned == 0) {
      return nullptr;
    }
    return with_faces_replaced(own, reshape, freed);
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

std::vector<ShapePtr> coincident_spheres_on_one_axis(const std::vector<const Shape*>& shapes) {
  std::vector<SphereFace> all;
  bool closes = false;
  for (std::size_t s = 0; s < shapes.size(); ++s) {
    if (shapes[s] == nullptr) {
      continue;
    }
    for (int f = 0; f < shapes[s]->face_count(); ++f) {
      const TopoDS_Face& face = shapes[s]->face(f);
      if (!on_sphere(face)) {
        continue;
      }
      if (const occ::handle<Geom_SphericalSurface> sphere = sphere_of(face); !sphere.IsNull()) {
        all.push_back({s, f, face, sphere->Sphere(), holds_pole_or_seam(face)});
        closes = closes || all.back().closes;
      }
    }
  }
  if (!closes || all.front().shape == all.back().shape) {
    return {};
  }
  try {
    OCC_CATCH_SIGNALS
    std::vector<ShapePtr> copies(shapes.size());
    std::vector<occ::handle<ShapeBuild_ReShape>> reshapes(shapes.size());
    std::vector<NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>> freed(shapes.size());
    std::vector<char> taken(all.size(), 0);
    bool any = false;
    for (std::size_t i = 0; i < all.size(); ++i) {
      if (taken[i] != 0) {
        continue;
      }
      // The faces on this one's sphere.
      std::vector<SphereFace> faces;
      std::vector<SphereFace> closing;
      for (std::size_t j = i; j < all.size(); ++j) {
        if (taken[j] != 0 || all[i].sphere.Location().Distance(all[j].sphere.Location()) > kOneSphere ||
            std::abs(all[i].sphere.Radius() - all[j].sphere.Radius()) > kOneSphere) {
          continue;
        }
        taken[j] = 1;
        faces.push_back(all[j]);
        if (all[j].closes) {
          closing.push_back(all[j]);
        }
      }
      const bool crossed = std::any_of(closing.begin(), closing.end(), [&faces](const SphereFace& a) {
        return std::any_of(faces.begin(), faces.end(), [&a](const SphereFace& b) {
          return a.shape != b.shape && seam_runs_inside(a, b);
        });
      });
      if (!crossed) {
        continue;
      }
      const std::optional<SeamPlace> seam = common_seam(faces, closing);
      if (!seam) {
        continue;
      }
      // All of them or none.
      std::vector<std::pair<const SphereFace*, TopoDS_Face>> rebuilt;
      bool whole = true;
      for (const SphereFace& on : closing) {
        if (one_seam(on.sphere.Position(), gp_Ax3(on.sphere.Location(), seam->axis, seam->middle))) {
          continue;
        }
        // The faces are rebuilt on copies: the edges get curves on the
        // turned sphere.
        if (!copies[on.shape]) {
          copies[on.shape] = working_copy(*shapes[on.shape]);
          reshapes[on.shape] = new ShapeBuild_ReShape;
        }
        const std::optional<TopoDS_Face> made = rebuilt_round(copies[on.shape]->face(on.index), *seam);
        if (!made) {
          whole = false;
          break;
        }
        rebuilt.emplace_back(&on, *made);
      }
      if (!whole) {
        continue;
      }
      for (const auto& [on, made] : rebuilt) {
        const TopoDS_Face& old = copies[on->shape]->face(on->index);
        free_seam_vertices(old, freed[on->shape]);
        reshapes[on->shape]->Replace(old.Oriented(TopAbs_FORWARD), made);
        any = true;
      }
    }
    if (!any) {
      return {};
    }
    std::vector<ShapePtr> out(shapes.size());
    for (std::size_t s = 0; s < shapes.size(); ++s) {
      // (A copy whose faces all stayed is not taken.)
      if (freed[s].IsEmpty()) {
        continue;
      }
      // (The names of a surface body's open edges are not carried over.)
      if (shapes[s]->has_open_edge_names()) {
        return {};
      }
      out[s] = with_faces_replaced(*copies[s], reshapes[s], freed[s]);
      if (!out[s]) {
        return {};
      }
      // (OCCT's checker found it valid, with_faces_replaced.)
      out[s]->set_checked_valid(true);
    }
    return out;
  } catch (const Standard_Failure&) {
    return {};
  }
}

std::vector<ShapePtr> spheres_turned_off_passing_faces(const std::vector<const Shape*>& shapes) {
  std::vector<SphereFace> all;
  bool closes = false;
  for (std::size_t s = 0; s < shapes.size(); ++s) {
    for (int f = 0; shapes[s] != nullptr && f < shapes[s]->face_count(); ++f) {
      const TopoDS_Face& face = shapes[s]->face(f);
      if (!on_sphere(face)) {
        continue;
      }
      if (const occ::handle<Geom_SphericalSurface> sphere = sphere_of(face); !sphere.IsNull()) {
        all.push_back({s, f, face, sphere->Sphere(), holds_pole_or_seam(face)});
        closes = closes || all.back().closes;
      }
    }
  }
  if (!closes) {
    return {};
  }
  try {
    OCC_CATCH_SIGNALS
    std::vector<std::optional<Bnd_Box>> boxes(shapes.size());
    const auto box_of_body = [&](std::size_t s) -> const Bnd_Box& {
      if (!boxes[s]) {
        boxes[s].emplace();
        BRepBndLib::Add(shapes[s]->occt(), *boxes[s]);
      }
      return *boxes[s];
    };
    std::vector<ShapePtr> out(shapes.size());
    std::vector<ShapePtr> copies(shapes.size());
    std::vector<occ::handle<ShapeBuild_ReShape>> reshapes(shapes.size());
    std::vector<NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>> freed(shapes.size());
    bool any = false;
    for (const SphereFace& on : all) {
      // (The names of a surface body's open edges are not carried over.)
      if (!on.closes || shapes[on.shape]->has_open_edge_names()) {
        continue;
      }
      const std::vector<gp_Pnt> poles = poles_of(on.face);
      if (poles.empty()) {
        continue;
      }
      bool beside = false;
      for (std::size_t s = 0; s < shapes.size() && !beside; ++s) {
        beside = shapes[s] != nullptr && s != on.shape && passes_beside(*shapes[s], box_of_body(s), poles, on.sphere);
      }
      // (A sphere that another body has too keeps the axis the two have:
      // coincident_spheres_on_one_axis.)
      if (!beside || std::any_of(all.begin(), all.end(), [&on](const SphereFace& other) {
            return other.shape != on.shape &&
                   other.sphere.Location().Distance(on.sphere.Location()) <= kOneSphere &&
                   std::abs(other.sphere.Radius() - on.sphere.Radius()) <= kOneSphere;
          })) {
        continue;
      }
      // The other bodies' faces that come near the ball.
      Bnd_Box ball;
      ball.Add(on.sphere.Location());
      ball.Enlarge(1.5 * on.sphere.Radius());
      BRep_Builder builder;
      TopoDS_Compound others;
      builder.MakeCompound(others);
      for (std::size_t s = 0; s < shapes.size(); ++s) {
        if (shapes[s] == nullptr || s == on.shape || box_of_body(s).IsOut(ball)) {
          continue;
        }
        for (int f = 0; f < shapes[s]->face_count(); ++f) {
          const TopoDS_Face& face = shapes[s]->face(f);
          TopLoc_Location place;
          Bnd_Box box;
          BRepBndLib::Add(face, box);
          if (!BRep_Tool::Surface(face, place).IsNull() && !box.IsVoid() && !box.IsOut(ball)) {
            builder.Add(others, face);
          }
        }
      }
      const std::vector<gp_Vec> edges = edge_directions({on});
      const std::optional<SeamPlace> seam = seam_away_from(on, others, edges);
      if (!seam) {
        continue;
      }
      if (edges.empty()) {
        if (ShapePtr anew = ball_made_anew(*shapes[on.shape], on, *seam)) {
          anew->set_checked_valid(true);
          out[on.shape] = std::move(anew);
          any = true;
          continue;
        }
      }
      if (!copies[on.shape]) {
        copies[on.shape] = working_copy(*shapes[on.shape]);
        reshapes[on.shape] = new ShapeBuild_ReShape;
      }
      const TopoDS_Face& old = copies[on.shape]->face(on.index);
      if (const std::optional<TopoDS_Face> made = rebuilt_round(old, *seam)) {
        free_seam_vertices(old, freed[on.shape]);
        reshapes[on.shape]->Replace(old.Oriented(TopAbs_FORWARD), *made);
      }
    }
    for (std::size_t s = 0; s < shapes.size(); ++s) {
      if (freed[s].IsEmpty()) {
        continue;
      }
      out[s] = with_faces_replaced(*copies[s], reshapes[s], freed[s]);
      if (out[s]) {
        // (OCCT's checker found it valid, with_faces_replaced.)
        out[s]->set_checked_valid(true);
        any = true;
      }
    }
    return any ? out : std::vector<ShapePtr>();
  } catch (const Standard_Failure&) {
    return {};
  }
}

} // namespace mitcad::geometry::detail
