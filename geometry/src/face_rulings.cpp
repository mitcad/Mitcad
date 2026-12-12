// SPDX-License-Identifier: MIT
#include "mitcad/geometry/face_rulings.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <memory>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepFill.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomConvert.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Mat.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "history.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "spine.hpp"
#include "sweep.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// Samples of the lines and across them.
constexpr int kLines = 9;
constexpr int kAlong = 9;

// The first piece of the face, or the face's refusal.
TopoDS_Face first_face(const Shape& shape, const std::string& face) {
  const std::vector<int> found = shape.find_faces(face);
  if (found.empty()) {
    throw std::invalid_argument(no_face_error(face));
  }
  return shape.face(found.front());
}

// The size of a shape's box, at least 1 mm.
double size_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::Add(shape, box);
  return box.IsVoid() ? 1.0 : std::max(1.0, std::sqrt(box.SquareExtent()));
}

// The unit normal of the surface at (u, v), or none where it has none (an
// apex).
bool normal_at(const occ::handle<Geom_Surface>& surface, double u, double v, gp_Vec& normal) {
  gp_Pnt p;
  gp_Vec du;
  gp_Vec dv;
  surface->D1(u, v, p, du, dv);
  normal = du.Crossed(dv);
  if (normal.Magnitude() <= 1.0e-12 * std::max(1.0, du.Magnitude() * dv.Magnitude())) {
    return false;
  }
  normal.Normalize();
  return true;
}

// A point of the surface at (u, v) of the face's range, the lines running
// along v when `along_v` (else along u): `line` picks the line, `at` the
// place along it, both from 0 to 1.
struct Lattice {
  occ::handle<Geom_Surface> surface;
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  bool along_v = true;

  std::pair<double, double> uv(double line, double at) const {
    if (along_v) {
      return {u0 + (u1 - u0) * line, v0 + (v1 - v0) * at};
    }
    return {u0 + (u1 - u0) * at, v0 + (v1 - v0) * line};
  }
  gp_Pnt point(double line, double at) const {
    const auto [u, v] = uv(line, at);
    return surface->Value(u, v);
  }
};

// Whether every sampled curve of the lattice's lines is straight within
// `tolerance`.
bool straight(const Lattice& lattice, double tolerance) {
  for (int i = 0; i < kLines; ++i) {
    const double line = static_cast<double>(i) / (kLines - 1);
    const gp_Pnt a = lattice.point(line, 0.0);
    const gp_Pnt b = lattice.point(line, 1.0);
    const gp_Vec chord(a, b);
    const double length = chord.Magnitude();
    for (int k = 1; k + 1 < kAlong; ++k) {
      const gp_Pnt p = lattice.point(line, static_cast<double>(k) / (kAlong - 1));
      const double off = length > 1.0e-12 ? gp_Vec(a, p).Crossed(chord).Magnitude() / length : a.Distance(p);
      if (off > tolerance) {
        return false;
      }
    }
  }
  return true;
}

// The across curve as a B-spline over [first, last] into the result.
void put_across(const occ::handle<Geom_Curve>& curve, double first, double last, FaceRulings& result) {
  occ::handle<Geom_BSplineCurve> spline =
      GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(curve, first, last));
  if (spline.IsNull()) {
    throw std::runtime_error("the curve across the face's lines could not be made");
  }
  if (spline->IsPeriodic()) {
    spline = occ::down_cast<Geom_BSplineCurve>(spline->Copy());
    spline->SetNotPeriodic();
  }
  result.degree = spline->Degree();
  result.poles.clear();
  result.weights.clear();
  result.knots.clear();
  for (int i = 1; i <= spline->NbPoles(); ++i) {
    result.poles.push_back(spline->Pole(i));
    if (spline->IsRational()) {
      result.weights.push_back(spline->Weight(i));
    }
  }
  const NCollection_Array1<double>& sequence = spline->KnotSequence();
  for (int i = sequence.Lower(); i <= sequence.Upper(); ++i) {
    result.knots.push_back(sequence(i));
  }
}

// The face's lines, classified (see face_rulings).
void classify(const Lattice& lattice, double size, FaceRulings& result) {
  const double tolerance = 1.0e-5 * size;
  // The normal stays the same along each line where it has one.
  for (int i = 0; i < kLines; ++i) {
    const double line = static_cast<double>(i) / (kLines - 1);
    gp_Vec first;
    bool has_first = false;
    for (int k = 0; k < kAlong; ++k) {
      const auto [u, v] = lattice.uv(line, static_cast<double>(k) / (kAlong - 1));
      gp_Vec normal;
      if (!normal_at(lattice.surface, u, v, normal)) {
        continue;
      }
      if (!has_first) {
        first = normal;
        has_first = true;
      } else if (first.Crossed(normal).Magnitude() > 1.0e-4 || first.Dot(normal) < 0.0) {
        result.kind = FaceRulings::Kind::Twisted;
        return;
      }
    }
  }
  // The lines' points and unit directions.
  std::vector<gp_Pnt> points;
  std::vector<gp_Vec> directions;
  for (int i = 0; i < kLines; ++i) {
    const double line = static_cast<double>(i) / (kLines - 1);
    const gp_Pnt a = lattice.point(line, 0.0);
    const gp_Vec d(a, lattice.point(line, 1.0));
    if (d.Magnitude() <= 1.0e-9 * size) {
      continue;
    }
    points.push_back(a);
    directions.push_back(d.Normalized());
  }
  if (points.size() < 2) {
    result.kind = FaceRulings::Kind::Bent;
    return;
  }
  bool parallel = true;
  for (const gp_Vec& d : directions) {
    parallel = parallel && d.Crossed(directions.front()).Magnitude() <= 1.0e-7;
  }
  if (parallel) {
    result.kind = FaceRulings::Kind::Cylinder;
    result.direction = gp_Dir(directions.front());
    return;
  }
  // The point nearest to every line (least squares): the sum of the
  // projections across each line.
  gp_Mat sum(0, 0, 0, 0, 0, 0, 0, 0, 0);
  gp_XYZ right(0, 0, 0);
  for (std::size_t i = 0; i < points.size(); ++i) {
    const gp_XYZ d = directions[i].XYZ();
    gp_Mat across(1, 0, 0, 0, 1, 0, 0, 0, 1);
    for (int r = 1; r <= 3; ++r) {
      for (int c = 1; c <= 3; ++c) {
        across.SetValue(r, c, across.Value(r, c) - d.Coord(r) * d.Coord(c));
      }
    }
    sum.Add(across);
    right += points[i].XYZ().Multiplied(across);
  }
  if (std::abs(sum.Determinant()) <= 1.0e-12) {
    result.kind = FaceRulings::Kind::Tangent;
    return;
  }
  const gp_XYZ apex = right.Multiplied(sum.Inverted());
  for (std::size_t i = 0; i < points.size(); ++i) {
    if (gp_Vec(points[i].XYZ() - apex).Crossed(directions[i]).Magnitude() > tolerance) {
      result.kind = FaceRulings::Kind::Tangent;
      return;
    }
  }
  result.kind = FaceRulings::Kind::Cone;
  result.apex = gp_Pnt(apex);
}

// A curve's 3D curve over its range (a model curve as an edge's).
struct Evaluated {
  occ::handle<Geom_Curve> curve;
  double first = 0.0;
  double last = 0.0;
};

Evaluated evaluated(const ModelCurve& model) {
  const TopoDS_Edge edge = detail::model_edge(model);
  Evaluated result;
  TopLoc_Location location;
  result.curve = BRep_Tool::Curve(edge, location, result.first, result.last);
  if (result.curve.IsNull()) {
    throw std::runtime_error("a curve on the face has no geometry");
  }
  if (!location.IsIdentity()) {
    result.curve = occ::down_cast<Geom_Curve>(result.curve->Transformed(location.Transformation()));
  }
  return result;
}

// The curve's points as the surface's parameters, each next to the one
// before (`start` the first's neighbour): a 2D B-spline through them at the
// curve's own parameters, more of them until the surface's points of it lie
// within `tolerance` of the curve between them. `start` becomes the last
// point's parameters.
occ::handle<Geom2d_BSplineCurve> on_surface(const Evaluated& curve, const occ::handle<Geom_Surface>& surface,
                                           ShapeAnalysis_Surface& analysis, gp_Pnt2d& start, double tolerance) {
  for (int n = 16; n <= 4096; n *= 2) {
    occ::handle<NCollection_HArray1<gp_Pnt2d>> points = new NCollection_HArray1<gp_Pnt2d>(1, n + 1);
    occ::handle<NCollection_HArray1<double>> params = new NCollection_HArray1<double>(1, n + 1);
    gp_Pnt2d previous = start;
    for (int i = 0; i <= n; ++i) {
      const double t = curve.first + (curve.last - curve.first) * i / n;
      previous = analysis.NextValueOfUV(previous, curve.curve->Value(t), tolerance);
      points->SetValue(i + 1, previous);
      params->SetValue(i + 1, t);
    }
    Geom2dAPI_Interpolate interpolate(points, params, false, 1.0e-12);
    interpolate.Perform();
    if (!interpolate.IsDone()) {
      throw std::runtime_error("a curve could not be laid onto the face");
    }
    const occ::handle<Geom2d_BSplineCurve> uv = interpolate.Curve();
    double worst = 0.0;
    for (int i = 0; i < n; ++i) {
      const double t = curve.first + (curve.last - curve.first) * (i + 0.5) / n;
      const gp_Pnt2d at = uv->Value(t);
      worst = std::max(worst, surface->Value(at.X(), at.Y()).Distance(curve.curve->Value(t)));
    }
    if (worst <= tolerance || n == 4096) {
      start = previous;
      return uv;
    }
  }
  throw std::runtime_error("a curve could not be laid onto the face");
}

// An edge on the surface by its parameter curve between the vertices.
TopoDS_Edge edge_on(const occ::handle<Geom2d_BSplineCurve>& uv, const occ::handle<Geom_Surface>& surface,
                    const TopoDS_Vertex& from, const TopoDS_Vertex& to, double first, double last,
                    double tolerance) {
  BRep_Builder builder;
  TopoDS_Edge edge;
  builder.MakeEdge(edge);
  builder.UpdateEdge(edge, uv, surface, TopLoc_Location(), tolerance);
  builder.Add(edge, from.Oriented(TopAbs_FORWARD));
  builder.Add(edge, to.Oriented(TopAbs_REVERSED));
  builder.Range(edge, first, last);
  if (!BRepLib::BuildCurve3d(edge, tolerance, GeomAbs_C1, 14, 10000)) {
    throw std::runtime_error("a curve could not be laid onto the face");
  }
  return edge;
}

// The signed area a loop of parameter curves encloses.
double uv_area(const std::vector<std::pair<occ::handle<Geom2d_BSplineCurve>, std::pair<double, double>>>& loop) {
  std::vector<gp_Pnt2d> points;
  for (const auto& [uv, range] : loop) {
    constexpr int kSamples = 32;
    for (int i = 0; i < kSamples; ++i) {
      points.push_back(uv->Value(range.first + (range.second - range.first) * i / kSamples));
    }
  }
  double area = 0.0;
  for (std::size_t i = 0; i < points.size(); ++i) {
    const gp_Pnt2d& p = points[i];
    const gp_Pnt2d& q = points[(i + 1) % points.size()];
    area += p.X() * q.Y() - q.X() * p.Y();
  }
  return area / 2.0;
}

// The orientation of `edge` in `face`.
TopAbs_Orientation orientation_in(const TopoDS_Face& face, const TopoDS_Edge& edge) {
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    if (e.Current().IsSame(edge)) {
      return e.Current().Orientation();
    }
  }
  throw std::runtime_error("a wall of the raised region does not meet its foot");
}

// One region raised on the surfaces `base` (the face's) and `top` (moved
// along its normals by `natural`, along the surface's own normals).
ShapePtr region_solid(const std::string& feature, const FaceRegion& region, const occ::handle<Geom_Surface>& base,
                      const occ::handle<Geom_Surface>& top, double natural, double tolerance) {
  BRep_Builder builder;
  ShapeAnalysis_Surface analysis(base);
  struct Loop {
    TopoDS_Wire base;
    TopoDS_Wire top;
    double area = 0.0;
  };
  if (!region.tops.empty() && region.tops.size() != region.loops.size()) {
    throw std::invalid_argument("a tapered region on the face has a top for each of its loops");
  }
  using UvCurves = std::vector<std::pair<occ::handle<Geom2d_BSplineCurve>, std::pair<double, double>>>;
  // The parameter curves of a loop's curves, each starting next to where
  // the one before ended (the first next to `seed`, when given).
  const auto parameter_curves = [&](const Path& curves, const gp_Pnt2d* seed) {
    std::vector<Evaluated> pieces;
    for (const PathCurve& piece : curves) {
      pieces.push_back(evaluated(piece.curve));
    }
    const gp_Pnt first = pieces.front().curve->Value(pieces.front().first);
    gp_Pnt2d at = seed != nullptr ? analysis.NextValueOfUV(*seed, first, tolerance)
                                  : analysis.ValueOfUV(first, tolerance);
    UvCurves uvs;
    for (const Evaluated& piece : pieces) {
      uvs.push_back({on_surface(piece, base, analysis, at, tolerance), {piece.first, piece.last}});
    }
    return uvs;
  };
  std::vector<Loop> loops;
  std::vector<std::pair<TopoDS_Edge, std::string>> named;
  for (std::size_t index = 0; index < region.loops.size(); ++index) {
    const Path& curves = region.loops[index];
    if (curves.empty()) {
      continue;
    }
    const UvCurves uvs = parameter_curves(curves, nullptr);
    const std::size_t count = uvs.size();
    // A tapered region's top (mitcad#4312): its own curves, one for each
    // of the loop's.
    UvCurves tops;
    if (!region.tops.empty()) {
      if (region.tops[index].size() != count) {
        throw std::invalid_argument("a tapered loop on the face has a top curve for each of its curves");
      }
      const gp_Pnt2d start = uvs.front().first->Value(uvs.front().second.first);
      tops = parameter_curves(region.tops[index], &start);
    }
    const UvCurves& upper = tops.empty() ? uvs : tops;
    // A vertex at each joint, shared by the curves that meet there.
    std::vector<TopoDS_Vertex> foot(count);
    std::vector<TopoDS_Vertex> head(count);
    for (std::size_t i = 0; i < count; ++i) {
      const gp_Pnt2d uv = uvs[i].first->Value(uvs[i].second.first);
      const gp_Pnt2d up = upper[i].first->Value(upper[i].second.first);
      builder.MakeVertex(foot[i], base->Value(uv.X(), uv.Y()), tolerance);
      builder.MakeVertex(head[i], top->Value(up.X(), up.Y()), tolerance);
    }
    Loop loop;
    builder.MakeWire(loop.base);
    builder.MakeWire(loop.top);
    for (std::size_t i = 0; i < count; ++i) {
      const std::size_t next = (i + 1) % count;
      const auto& [uv, range] = uvs[i];
      const auto& [up, up_range] = upper[i];
      const TopoDS_Edge b = edge_on(uv, base, foot[i], foot[next], range.first, range.second, tolerance);
      const TopoDS_Edge t = edge_on(up, top, head[i], head[next], up_range.first, up_range.second, tolerance);
      builder.Add(loop.base, b);
      builder.Add(loop.top, t);
      named.emplace_back(b, curves[i].name);
    }
    loop.base.Closed(true);
    loop.top.Closed(true);
    loop.area = uv_area(uvs);
    loops.push_back(loop);
  }
  if (loops.empty()) {
    throw std::invalid_argument("a region on the face has no curves");
  }
  // The outer loop counter-clockwise in the surface's parameters, the
  // holes clockwise, so that the faces' normals are the surface's.
  TopoDS_Face foot_face;
  TopoDS_Face top_face;
  builder.MakeFace(foot_face, base, TopLoc_Location(), tolerance);
  builder.MakeFace(top_face, top, TopLoc_Location(), tolerance);
  for (std::size_t i = 0; i < loops.size(); ++i) {
    const bool turn = (i == 0) == (loops[i].area < 0.0);
    builder.Add(foot_face, turn ? TopoDS::Wire(loops[i].base.Reversed()) : loops[i].base);
    builder.Add(top_face, turn ? TopoDS::Wire(loops[i].top.Reversed()) : loops[i].top);
  }
  // The solid's faces point out of it: the top's away from the foot.
  if (natural > 0.0) {
    foot_face.Reverse();
  } else {
    top_face.Reverse();
  }
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  builder.Add(shell, foot_face);
  builder.Add(shell, top_face);
  std::vector<std::pair<TopoDS_Face, std::string>> walls;
  for (const Loop& loop : loops) {
    BRepOffsetAPI_ThruSections sections(false, true, tolerance);
    sections.CheckCompatibility(false);
    sections.AddWire(loop.base);
    sections.AddWire(loop.top);
    detail::build(sections);
    if (!sections.IsDone()) {
      throw std::runtime_error("the walls of the raised region could not be built");
    }
    for (TopExp_Explorer e(loop.base, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Shape generated = sections.GeneratedFace(e.Current());
      if (generated.IsNull() || generated.ShapeType() != TopAbs_FACE) {
        throw std::runtime_error("a curve of the region has no wall");
      }
      TopoDS_Face wall = TopoDS::Face(generated);
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      // Each edge runs one way in one face and the other way in the other.
      if (orientation_in(wall, edge) == orientation_in(foot_face, edge)) {
        wall.Reverse();
      }
      builder.Add(shell, wall);
      for (const auto& [source, name] : named) {
        if (source.IsSame(edge)) {
          walls.emplace_back(wall, name);
        }
      }
    }
  }
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  BRepLib::SameParameter(solid, tolerance, true);
  BRepLib::OrientClosedSolid(solid);
  detail::FaceNamer namer(solid);
  namer.add(foot_face, face_name(feature, "start", region.key));
  namer.add(top_face, face_name(feature, "end", region.key));
  for (const auto& [wall, name] : walls) {
    namer.add(wall, face_name(feature, "side", name));
  }
  return namer.shape();
}

} // namespace

FaceRulings face_rulings(const Shape& shape, const std::string& face) {
  return detail::run("face rulings", [&] {
    const TopoDS_Face found = first_face(shape, face);
    FaceRulings result;
    Lattice lattice;
    lattice.surface = BRep_Tool::Surface(found);
    if (lattice.surface.IsNull()) {
      throw std::invalid_argument(face_error(face, "the face has no surface", "face " + face + " has no surface"));
    }
    BRepTools::UVBounds(found, lattice.u0, lattice.u1, lattice.v0, lattice.v1);
    const double um = (lattice.u0 + lattice.u1) / 2.0;
    const double vm = (lattice.v0 + lattice.v1) / 2.0;
    result.point = lattice.surface->Value(um, vm);
    gp_Vec normal;
    if (!normal_at(lattice.surface, um, vm, normal)) {
      throw std::invalid_argument(
          face_error(face, "the face has no normal at its middle", "face " + face + " has no normal at its middle"));
    }
    if (found.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    result.normal = gp_Dir(normal);
    switch (BRepAdaptor_Surface(found, false).GetType()) {
    case GeomAbs_Plane:
      result.kind = FaceRulings::Kind::Plane;
      return result;
    case GeomAbs_Sphere:
    case GeomAbs_Torus:
      result.kind = FaceRulings::Kind::Bent;
      return result;
    default:
      break;
    }
    const double size = size_of(found);
    lattice.along_v = true;
    if (!straight(lattice, 1.0e-5 * size)) {
      lattice.along_v = false;
      if (!straight(lattice, 1.0e-5 * size)) {
        result.kind = FaceRulings::Kind::Bent;
        return result;
      }
    }
    classify(lattice, size, result);
    if (result.kind == FaceRulings::Kind::Cone || result.kind == FaceRulings::Kind::Cylinder) {
      // Across the lines through the middle, over the face's whole range.
      if (lattice.along_v) {
        put_across(lattice.surface->VIso(vm), lattice.u0, lattice.u1, result);
      } else {
        put_across(lattice.surface->UIso(um), lattice.v0, lattice.v1, result);
      }
    }
    return result;
  });
}

ShapePtr face_emboss(const Shape& body, const FaceEmbossSpec& spec) {
  return detail::run("face emboss", [&] {
    if (!(std::isfinite(spec.offset) && spec.offset != 0.0)) {
      throw std::invalid_argument("the height along the face's normals must be a number other than zero");
    }
    if (spec.regions.empty()) {
      throw std::invalid_argument("no regions to raise on the face");
    }
    const TopoDS_Face found = first_face(body, spec.face);
    const occ::handle<Geom_Surface> base = BRep_Tool::Surface(found);
    if (base.IsNull()) {
      throw std::invalid_argument(
          face_error(spec.face, "the face has no surface", "face " + spec.face + " has no surface"));
    }
    // Out of the material along the face's normal: against the surface's
    // own normal on a reversed face.
    const double natural = found.Orientation() == TopAbs_REVERSED ? -spec.offset : spec.offset;
    const occ::handle<Geom_Surface> top = new Geom_OffsetSurface(base, natural);
    const double tolerance = 1.0e-7 * std::max(size_of(found), std::abs(spec.offset));
    std::vector<ShapePtr> parts;
    for (const FaceRegion& region : spec.regions) {
      parts.push_back(region_solid(spec.feature, region, base, top, natural, tolerance));
    }
    return detail::finished(*detail::fused(parts, "the raised profiles"), "the raised profiles");
  });
}

ShapePtr ruled_bands(const std::string& feature, const std::vector<RuledBand>& bands) {
  return detail::run("ruled bands", [&] {
    if (bands.empty()) {
      throw std::invalid_argument("no curves to split along");
    }
    BRep_Builder builder;
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    std::vector<Shape::NamedFace> named;
    for (const RuledBand& band : bands) {
      const TopoDS_Face face = BRepFill::Face(detail::model_edge(band.from), detail::model_edge(band.to));
      if (face.IsNull()) {
        throw std::runtime_error("a curve could not be laid onto the face");
      }
      builder.Add(compound, face);
      named.push_back({face, {face_name(feature, "band", band.name)}});
    }
    return std::make_shared<Shape>(compound, named);
  });
}

} // namespace mitcad::geometry
