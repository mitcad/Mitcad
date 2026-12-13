// SPDX-License-Identifier: MIT
#include "sphere_poles.hpp"

#include <algorithm>
#include <cmath>
#include <memory>
#include <optional>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_HSequence.hxx>
#include <NCollection_Map.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_FreeBounds.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeFix_Face.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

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
      for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
        if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face)) {
          for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
            freed.Add(v.Current());
          }
        }
      }
      reshape->Replace(face.Oriented(TopAbs_FORWARD), *rebuilt);
      ++turned;
    }
    if (turned == 0) {
      return nullptr;
    }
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
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

} // namespace mitcad::geometry::detail
