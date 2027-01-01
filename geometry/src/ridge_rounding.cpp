// SPDX-License-Identifier: MIT
#include "ridge_rounding.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <optional>

#include <BOPAlgo_GlueEnum.hxx>
#include <BOPAlgo_Splitter.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomConvert.hxx>
#include <GeomFill.hxx>
#include <GeomLProp_SLProps.hxx>
#include <GeomLib.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BoundedSurface.hxx>
#include <Geom_Plane.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs_State.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

namespace mitcad::geometry::detail {
namespace {

using SurfaceHandle = occ::handle<Geom_Surface>;

// A wall ends where it bends tighter than this many times the ball's radius:
// up to there the kernel rolls the ball along it.
constexpr double kBendRoom = 2.0;
// How deep under the face's lowest point the body is cut, in radii: under the
// roundings of every corner sharper than 45 degrees.
constexpr double kCutDepth = 2.5;
// How far the blocks reach past the face on every side, in radii.
constexpr double kMargin = 6.0;
// The picked face's and the walls' own surfaces and what was run on from them
// are one where they differ by no more than this.
constexpr double kSameSurface = 1.0e-7;

// How exactly the kernel's fillet gives the line where a rounding touches a face
// (its default tolerance in space). Two blocks share the picked face, and a
// boolean that takes their contact lines for more exact than this finds slivers of
// that width along them.
constexpr double kContactLine = 1.0e-4;
// A face narrower than this share of the radius is a sliver along a line where
// a rounding touches the face, not a face of the result.
constexpr double kThin = 2.0e-3;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1.0e-7, true);
  return props.Mass();
}

bool holds_point(const TopoDS_Shape& solid, const gp_Pnt& p) {
  return BRepClass3d_SolidClassifier(solid, p, 1.0e-7).State() == TopAbs_IN;
}

std::vector<TopoDS_Shape> solids_of(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Shape> solids;
  for (TopExp_Explorer x(shape, TopAbs_SOLID); x.More(); x.Next()) {
    solids.push_back(x.Current());
  }
  return solids;
}

SurfaceHandle raw_surface(const TopoDS_Shape& face) {
  TopLoc_Location location;
  return BRep_Tool::Surface(TopoDS::Face(face), location);
}

std::string number(double value) {
  char text[32];
  std::snprintf(text, sizeof text, "%.7g", value);
  return text;
}

// The picked face seen along its mean normal: x along its longest extent, z
// out of the material.
struct Frame {
  gp_Pnt origin;
  gp_Dir x, y, z;
  std::array<double, 3> low{}, high{};

  double at(const gp_Pnt& p, int axis) const {
    const gp_Vec v(origin, p);
    return v.Dot(gp_Vec(axis == 0 ? x : axis == 1 ? y : z));
  }
  gp_Pnt point(double a, double b, double c) const {
    return origin.Translated(gp_Vec(x) * a + gp_Vec(y) * b + gp_Vec(z) * c);
  }
};

std::optional<Frame> frame_of(const TopoDS_Face& face, const std::vector<RidgeSide>& sides) {
  constexpr int kPoints = 64;
  const SurfaceHandle surface = BRep_Tool::Surface(face);
  std::vector<gp_Pnt> points;
  gp_Vec normal(0, 0, 0);
  gp_XYZ sum(0, 0, 0);
  for (const RidgeSide& side : sides) {
    double first = 0.0, last = 0.0;
    const occ::handle<Geom2d_Curve> on = BRep_Tool::CurveOnSurface(side.edge, face, first, last);
    if (on.IsNull()) {
      return std::nullopt;
    }
    for (int i = 0; i <= kPoints; ++i) {
      const gp_Pnt2d uv = on->Value(first + (last - first) * i / kPoints);
      gp_Pnt p;
      gp_Vec du, dv;
      surface->D1(uv.X(), uv.Y(), p, du, dv);
      points.push_back(p);
      sum += p.XYZ();
      const gp_Vec n = du.Crossed(dv);
      if (n.Magnitude() > 1.0e-12) {
        normal += n.Normalized();
      }
    }
  }
  if (normal.Magnitude() < 0.5 * static_cast<double>(points.size())) {
    return std::nullopt; // (A face bent by far too much for one plane under it.)
  }
  Frame frame;
  frame.origin = gp_Pnt(sum / static_cast<double>(points.size()));
  frame.z = gp_Dir(face.Orientation() == TopAbs_REVERSED ? normal.Reversed() : normal);
  gp_Vec longest(0, 0, 0);
  for (const gp_Pnt& p : points) {
    gp_Vec v(frame.origin, p);
    v -= gp_Vec(frame.z) * v.Dot(gp_Vec(frame.z));
    if (v.Magnitude() > longest.Magnitude()) {
      longest = v;
    }
  }
  if (longest.Magnitude() < 1.0e-6) {
    return std::nullopt;
  }
  frame.x = gp_Dir(longest);
  frame.y = frame.z.Crossed(frame.x);
  frame.low.fill(1.0e100);
  frame.high.fill(-1.0e100);
  for (const gp_Pnt& p : points) {
    for (int axis = 0; axis < 3; ++axis) {
      const std::size_t a = static_cast<std::size_t>(axis);
      frame.low[a] = std::min(frame.low[a], frame.at(p, axis));
      frame.high[a] = std::max(frame.high[a], frame.at(p, axis));
    }
  }
  return frame;
}

// `surface` between the parameters, run on tangentially by `by` past each of its
// four sides. Inside the parameters it is the same surface with the same
// parameters.
SurfaceHandle run_on(const SurfaceHandle& surface, double u0, double u1, double v0, double v1, double by) {
  occ::handle<Geom_BoundedSurface> bounded =
      GeomConvert::SurfaceToBSplineSurface(new Geom_RectangularTrimmedSurface(surface, u0, u1, v0, v1));
  for (const bool in_u : {true, false}) {
    for (const bool after : {true, false}) {
      GeomLib::ExtendSurfByLength(bounded, by, 1, in_u, after);
    }
  }
  return bounded;
}

// The plane of a flat surface, which needs no running on; null for another one.
SurfaceHandle plane_of(const SurfaceHandle& surface) {
  const auto trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(surface);
  const SurfaceHandle basis = trimmed.IsNull() ? surface : trimmed->BasisSurface();
  return occ::down_cast<Geom_Plane>(basis).IsNull() ? SurfaceHandle() : basis;
}

// A side's wall for its block.
struct Wall {
  SurfaceHandle surface;    // run on, or the wall's own plane
  bool along_u = true;      // the parameter that runs along the edge
  bool ends_in_bend[2] = {}; // at the edge's start and end, in the outline's order
  double bend_at[2] = {};   // the parameter along the edge where the bend begins there
};

// Null with `why` set where the wall has no place for the ball.
std::optional<Wall> wall_of(const RidgeSide& side, const Frame& frame, double radius, double by, std::string& why) {
  const SurfaceHandle surface = BRep_Tool::Surface(side.wall);
  double first = 0.0, last = 0.0;
  const occ::handle<Geom2d_Curve> on = BRep_Tool::CurveOnSurface(side.edge, side.wall, first, last);
  if (surface.IsNull() || on.IsNull() || BRep_Tool::IsClosed(side.edge, side.wall)) {
    why = "a side without a curve of its own on its wall";
    return std::nullopt;
  }
  Wall wall;
  wall.surface = plane_of(surface);
  if (!wall.surface.IsNull()) {
    return wall;
  }
  // The edge's extent in the wall's parameters.
  constexpr int kPoints = 200;
  std::array<double, 2> low{1.0e100, 1.0e100}, high{-1.0e100, -1.0e100};
  for (int i = 0; i <= kPoints; ++i) {
    const gp_Pnt2d uv = on->Value(first + (last - first) * i / kPoints);
    for (std::size_t k = 0; k < 2; ++k) {
      low[k] = std::min(low[k], uv.Coord(static_cast<int>(k) + 1));
      high[k] = std::max(high[k], uv.Coord(static_cast<int>(k) + 1));
    }
  }
  gp_Pnt middle;
  std::array<gp_Vec, 2> d;
  const gp_Pnt2d at = on->Value(0.5 * (first + last));
  surface->D1(at.X(), at.Y(), middle, d[0], d[1]);
  if (d[0].Magnitude() < 1.0e-9 || d[1].Magnitude() < 1.0e-9) {
    why = "a wall whose parameters stand still";
    return std::nullopt;
  }
  wall.along_u = d[0].Magnitude() * (high[0] - low[0]) >= d[1].Magnitude() * (high[1] - low[1]);
  const std::size_t along = wall.along_u ? 0 : 1, across = 1 - along;
  const double from = low[along], to = high[along];
  // As much of the wall's own surface as the block needs: a radius past the edge, and
  // down past the cut.
  const double step = radius / d[along].Magnitude();
  low[along] -= step;
  high[along] += step;
  const double deep = (frame.high[2] - frame.low[2] + (kCutDepth + 1.0) * radius) / d[across].Magnitude();
  const bool down = d[across].Dot(gp_Vec(frame.z)) < 0.0; // (into the material as the parameter grows)
  low[across] -= down ? radius / d[across].Magnitude() : deep;
  high[across] += down ? deep : radius / d[across].Magnitude();
  double bounds[4] = {};
  surface->Bounds(bounds[0], bounds[1], bounds[2], bounds[3]);
  for (std::size_t k = 0; k < 2; ++k) {
    if (!(k == 0 ? surface->IsUPeriodic() : surface->IsVPeriodic())) {
      low[k] = std::max(low[k], bounds[2 * k]);
      high[k] = std::min(high[k], bounds[2 * k + 1]);
    }
  }
  const auto tight = [&](double w) {
    constexpr int kAcross = 4;
    for (int i = 0; i <= kAcross; ++i) {
      const double c = low[across] + (high[across] - low[across]) * i / kAcross;
      GeomLProp_SLProps props(surface, wall.along_u ? w : c, wall.along_u ? c : w, 2, 1.0e-12);
      // (Asked before the curvatures: they are not worked out without it.)
      if (!props.IsCurvatureDefined() ||
          std::max(std::abs(props.MaxCurvature()), std::abs(props.MinCurvature())) * radius * kBendRoom > 1.0) {
        return true;
      }
    }
    return false;
  };
  constexpr int kSteps = 1000;
  const double start = low[along], length = high[along] - low[along];
  const auto parameter = [&](int i) { return start + length * i / kSteps; };
  int a = 0;
  int b = kSteps;
  while (a <= b && tight(parameter(a))) {
    ++a;
  }
  while (b > a && tight(parameter(b))) {
    --b;
  }
  if (a >= b) {
    why = "a wall that bends tighter than the ball all along";
    return std::nullopt;
  }
  for (int i = a; i <= b; ++i) {
    if (tight(parameter(i))) {
      why = "a wall that bends tighter than the ball between its ends";
      return std::nullopt;
    }
  }
  const auto begins = [&](double loose, double bent) {
    for (int i = 0; i < 60; ++i) {
      const double w = 0.5 * (loose + bent);
      (tight(w) ? bent : loose) = w;
    }
    return loose;
  };
  low[along] = a == 0 ? start : begins(parameter(a), parameter(a - 1));
  high[along] = b == kSteps ? start + length : begins(parameter(b), parameter(b + 1));
  // Which end of the edge, in the outline's order, has the low parameter.
  const bool reversed = side.edge.Orientation() == TopAbs_REVERSED;
  const double w0 = on->Value(reversed ? last : first).Coord(static_cast<int>(along) + 1);
  const double w1 = on->Value(reversed ? first : last).Coord(static_cast<int>(along) + 1);
  const std::size_t at_low = w0 <= w1 ? 0 : 1;
  const double least = 1.0e-9 * (to - from);
  wall.ends_in_bend[at_low] = low[along] > from + least;
  wall.bend_at[at_low] = low[along];
  wall.ends_in_bend[1 - at_low] = high[along] < to - least;
  wall.bend_at[1 - at_low] = high[along];
  wall.surface = run_on(surface, low[0], high[0], low[1], high[1], by);
  return wall;
}

// The part of `solid` on the side of `surface` that holds `inside`.
TopoDS_Shape behind(const TopoDS_Shape& solid, const SurfaceHandle& surface, const gp_Pnt& inside, double size) {
  const bool plane = !occ::down_cast<Geom_Plane>(surface).IsNull();
  double u = 0.0, v = 0.0;
  if (plane) {
    GeomAPI_ProjectPointOnSurf foot(inside, surface);
    foot.LowerDistanceParameters(u, v);
  }
  const TopoDS_Face face =
      plane ? BRepBuilderAPI_MakeFace(surface, u - size, u + size, v - size, v + size, 1.0e-7).Face()
            : BRepBuilderAPI_MakeFace(surface, 1.0e-7).Face();
  return BRepAlgoAPI_Common(solid, BRepPrimAPI_MakeHalfSpace(face, inside).Solid()).Shape();
}

// The faces of `shape` narrower than `width`, by their area and outline.
int slivers_of(const TopoDS_Shape& shape, double width) {
  int count = 0;
  for (TopExp_Explorer x(shape, TopAbs_FACE); x.More(); x.Next()) {
    GProp_GProps area, outline;
    BRepGProp::SurfaceProperties(x.Current(), area);
    BRepGProp::LinearProperties(x.Current(), outline);
    count += 2.0 * std::abs(area.Mass()) < width * outline.Mass() ? 1 : 0;
  }
  return count;
}

// The common part of two solids that both hold `inside`, without slivers; null
// where the kernel does not give it in either order. (It can come out valid and empty
// though the solids overlap.) `why` then says what each try gave.
TopoDS_Shape common_of(const TopoDS_Shape& a, const TopoDS_Shape& b, const gp_Pnt& inside, double width,
                       std::string& why) {
  const double most = std::min(volume_of(a), volume_of(b)) * (1.0 + 1.0e-6);
  for (const double fuzzy : {kContactLine, 0.0}) {
    for (const bool turned : {false, true}) {
      BRepAlgoAPI_Common common;
      NCollection_List<TopoDS_Shape> arguments, tools;
      arguments.Append(turned ? b : a);
      tools.Append(turned ? a : b);
      common.SetArguments(arguments);
      common.SetTools(tools);
      common.SetNonDestructive(true);
      common.SetFuzzyValue(fuzzy);
      common.Build();
      std::vector<TopoDS_Shape> solids =
          common.HasErrors() ? std::vector<TopoDS_Shape>() : solids_of(common.Shape());
      if (solids.size() == 1 && slivers_of(solids[0], width) > 0) {
        // (A strip of a face along the line where a rounding touches it, cut off by
        // that line found a second time: one face with the rest of its surface.)
        ShapeUpgrade_UnifySameDomain unify(solids[0], true, true, false);
        unify.Build();
        solids = solids_of(unify.Shape());
      }
      std::string fault;
      if (solids.size() != 1) {
        fault = std::to_string(solids.size()) + " solids";
      } else if (!BRepCheck_Analyzer(solids[0]).IsValid()) {
        fault = "not valid";
      } else if (!holds_point(solids[0], inside) || volume_of(solids[0]) > most) {
        fault = "not the common part";
      } else if (const int slivers = slivers_of(solids[0], width)) {
        fault = std::to_string(slivers) + " slivers";
      } else {
        return solids[0];
      }
      why += (why.empty() ? "" : ", ") + fault + " with fuzzy " + number(fuzzy) + (turned ? ", turned" : "");
    }
  }
  return TopoDS_Shape();
}

std::vector<TopoDS_Shape> pieces_of(const TopoDS_Shape& solid, const TopoDS_Shape& tool) {
  BOPAlgo_Splitter splitter;
  splitter.AddArgument(solid);
  splitter.AddTool(tool);
  splitter.SetNonDestructive(true);
  splitter.Perform();
  return splitter.HasErrors() ? std::vector<TopoDS_Shape>() : solids_of(splitter.Shape());
}

// Whether every vertex of `shape` lies in or on `solid`.
bool lies_in(const TopoDS_Shape& shape, const TopoDS_Shape& solid, double tolerance) {
  BRepClass3d_SolidClassifier classifier(solid);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(shape, TopAbs_VERTEX, vertices);
  for (int v = 1; v <= vertices.Extent(); ++v) {
    classifier.Perform(BRep_Tool::Pnt(TopoDS::Vertex(vertices(v))), tolerance);
    if (classifier.State() == TopAbs_OUT) {
      return false;
    }
  }
  return true;
}

// The body's own material in the bend, inside of a rounded block. The block's
// wall touches the bend's where it begins, and there the exact boolean can miss
// the cut: then with the least fuzzy value that makes it.
TopoDS_Shape nose_in(const TopoDS_Shape& nose, const TopoDS_Shape& block, double radius, double& fuzzy) {
  const double before = volume_of(nose);
  for (const double value : {0.0, 1.0e-6, 1.0e-5, 1.0e-4}) {
    BRepAlgoAPI_Common common;
    NCollection_List<TopoDS_Shape> arguments, tools;
    arguments.Append(nose);
    tools.Append(block);
    common.SetArguments(arguments);
    common.SetTools(tools);
    common.SetNonDestructive(true);
    common.SetFuzzyValue(value);
    common.Build();
    if (common.HasErrors()) {
      continue;
    }
    const std::vector<TopoDS_Shape> solids = solids_of(common.Shape());
    if (solids.size() != 1 || !BRepCheck_Analyzer(solids[0]).IsValid()) {
      continue;
    }
    const double after = volume_of(solids[0]);
    if (after > 0.0 && after < before && lies_in(solids[0], block, 1.0e-3 * radius)) {
      fuzzy = value;
      return solids[0];
    }
  }
  return TopoDS_Shape();
}

// Puts the faces of `shape` on the surface `from`, run on from the surface of `original`,
// back on that one, where both are the same with the same parameters: joined
// to the body they are then one face with it.
void on_own_surface(const TopoDS_Shape& shape, const SurfaceHandle& from, const TopoDS_Face& original) {
  TopLoc_Location location;
  const SurfaceHandle raw = BRep_Tool::Surface(original, location);
  const SurfaceHandle own = BRep_Tool::Surface(original);
  BRep_Builder builder;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  for (int f = 1; f <= faces.Extent(); ++f) {
    const TopoDS_Face face = TopoDS::Face(faces(f));
    TopLoc_Location old;
    if (BRep_Tool::Surface(face, old) != from || !old.IsIdentity()) {
      continue;
    }
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    bool same = true;
    constexpr int kGrid = 8;
    for (int i = 0; same && i <= kGrid; ++i) {
      for (int j = 0; same && j <= kGrid; ++j) {
        const double u = u0 + (u1 - u0) * i / kGrid, v = v0 + (v1 - v0) * j / kGrid;
        same = from->Value(u, v).Distance(own->Value(u, v)) <= kSameSurface;
      }
    }
    if (!same) {
      continue;
    }
    for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
      double first = 0.0, last = 0.0;
      const occ::handle<Geom2d_Curve> on = BRep_Tool::CurveOnSurface(edge, face, first, last);
      if (!on.IsNull()) {
        builder.UpdateEdge(edge, on, raw, location, BRep_Tool::Tolerance(edge));
        builder.Range(edge, raw, location, first, last);
      }
    }
    builder.UpdateFace(face, raw, location, BRep_Tool::Tolerance(face));
  }
}

// Solids beside each other as one; null where they do not join.
TopoDS_Shape joined(const TopoDS_Shape& a, const std::vector<TopoDS_Shape>& others) {
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(a);
  double volume = volume_of(a);
  for (const TopoDS_Shape& other : others) {
    tools.Append(other);
    volume += volume_of(other);
  }
  BRepAlgoAPI_Fuse fuse;
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.SetGlue(BOPAlgo_GlueShift);
  fuse.Build();
  if (fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  const std::vector<TopoDS_Shape> solids = solids_of(fuse.Shape());
  return solids.size() == 1 && BRepCheck_Analyzer(solids[0]).IsValid() &&
                 std::abs(volume_of(solids[0]) - volume) <= 1.0e-5 * volume
             ? solids[0]
             : TopoDS_Shape();
}

} // namespace

RidgeRounding rounded_into_ridge(const TopoDS_Shape& body, const TopoDS_Face& face, const std::vector<RidgeSide>& sides,
                                 double radius, const std::function<void(const std::string&)>& told) {
  RidgeRounding result;
  const auto failed = [&result](const std::string& why) {
    result.why = why;
    result.shape = TopoDS_Shape();
    return result;
  };
  if (sides.size() < 3 || !(radius > 0.0) || solids_of(body).size() != 1) {
    return failed("no solid with a face of three sides or more");
  }
  const std::optional<Frame> frame = frame_of(face, sides);
  if (!frame) {
    return failed("a face that is bent too much");
  }
  const double cut = frame->low[2] - kCutDepth * radius;
  const double margin = kMargin * radius;
  const double thin = kThin * radius;
  const std::array<double, 3> extent{frame->high[0] - frame->low[0] + 2.0 * margin,
                                     frame->high[1] - frame->low[1] + 2.0 * margin,
                                     frame->high[2] - cut + 2.0 * margin};
  const double size = std::sqrt(extent[0] * extent[0] + extent[1] * extent[1] + extent[2] * extent[2]);
  const TopoDS_Shape box =
      BRepPrimAPI_MakeBox(
          gp_Ax2(frame->point(frame->low[0] - margin, frame->low[1] - margin, cut - margin), frame->z, frame->x),
          extent[0], extent[1], extent[2])
          .Shape();
  // The walls, each up to the bend, and the bend: where the end of one side and the
  // start of the next lie in it.
  std::vector<Wall> walls;
  for (std::size_t i = 0; i < sides.size(); ++i) {
    std::string why;
    const std::optional<Wall> wall = wall_of(sides[i], *frame, radius, size, why);
    if (!wall) {
      return failed("side " + std::to_string(i + 1) + " of " + std::to_string(sides.size()) + ": " + why);
    }
    walls.push_back(*wall);
  }
  std::size_t before = sides.size();
  int bends = 0;
  for (std::size_t i = 0; i < sides.size(); ++i) {
    const std::size_t next = (i + 1) % sides.size();
    if (walls[i].ends_in_bend[1] != walls[next].ends_in_bend[0]) {
      return failed("a bend on one side of a corner only");
    }
    if (walls[i].ends_in_bend[1]) {
      before = i;
      ++bends;
    }
  }
  if (bends != 1) {
    return failed(std::to_string(bends) + " corners in a bend tighter than the ball, not one");
  }
  const std::array<std::size_t, 2> beside{before, (before + 1) % sides.size()};

  // A point of the body under the face, above the cut.
  GProp_GProps middle;
  BRepGProp::SurfaceProperties(face, middle);
  const gp_Pnt centre = middle.CentreOfMass();
  const gp_Pnt inside =
      frame->point(frame->at(centre, 0), frame->at(centre, 1), frame->low[2] - 0.5 * kCutDepth * radius);
  if (!holds_point(body, inside)) {
    return failed("no material under the face's middle");
  }

  // The body's part above the cut, which only the face and its walls may bound.
  const occ::handle<Geom_Plane> plane = new Geom_Plane(frame->point(0, 0, cut), frame->z);
  Bnd_Box bounds;
  BRepBndLib::Add(body, bounds);
  const double all = 2.0 * std::sqrt(bounds.SquareExtent()) + size;
  std::vector<TopoDS_Shape> rest = pieces_of(body, BRepBuilderAPI_MakeFace(plane, -all, all, -all, all, 1.0e-7).Face());
  const auto top =
      std::find_if(rest.begin(), rest.end(), [&](const TopoDS_Shape& s) { return holds_point(s, inside); });
  if (rest.size() < 2 || top == rest.end()) {
    return failed("the plane under the roundings does not divide the body");
  }
  const TopoDS_Shape own = *top;
  rest.erase(top);
  for (TopExp_Explorer x(own, TopAbs_FACE); x.More(); x.Next()) {
    const SurfaceHandle surface = raw_surface(x.Current());
    if (surface != plane && surface != raw_surface(face) &&
        std::none_of(sides.begin(), sides.end(),
                     [&](const RidgeSide& side) { return raw_surface(side.wall) == surface; })) {
      return failed("another face than the walls lies beside the roundings");
    }
  }

  // The blocks, each with its rounding.
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const SurfaceHandle own_top = BRep_Tool::Surface(face);
  const SurfaceHandle top_plane = plane_of(own_top);
  const SurfaceHandle top_surface = top_plane.IsNull() ? run_on(own_top, u0, u1, v0, v1, size) : top_plane;
  const TopoDS_Shape under = behind(box, top_surface, inside, size);
  std::vector<TopoDS_Shape> blocks;
  for (std::size_t i = 0; i < sides.size(); ++i) {
    const std::string words = "side " + std::to_string(i + 1) + " of " + std::to_string(sides.size());
    const Wall& wall = walls[i];
    const TopoDS_Shape block = behind(under, wall.surface, inside, size);
    if (solids_of(block).size() != 1 || !BRepCheck_Analyzer(block).IsValid() || !holds_point(block, inside)) {
      return failed(words + ": its block is not one valid solid");
    }
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
    TopExp::MapShapesAndAncestors(block, TopAbs_EDGE, TopAbs_FACE, faces_of);
    BRepFilletAPI_MakeFillet fillet(block);
    for (int e = 1; e <= faces_of.Extent(); ++e) {
      bool of_wall = false;
      bool of_top = false;
      for (const TopoDS_Shape& one : faces_of(e)) {
        of_wall = of_wall || raw_surface(one) == wall.surface;
        of_top = of_top || raw_surface(one) == top_surface;
      }
      const TopoDS_Edge& edge = TopoDS::Edge(faces_of.FindKey(e));
      if (of_wall && of_top && fillet.Contour(edge) == 0) {
        fillet.Add(radius, edge);
      }
    }
    if (fillet.NbContours() != 1) {
      return failed(words + ": its block has " + std::to_string(fillet.NbContours()) + " edges to round");
    }
    fillet.Build();
    if (!fillet.IsDone() || !BRepCheck_Analyzer(fillet.Shape()).IsValid() || solids_of(fillet.Shape()).size() != 1) {
      return failed(words + ": its block is not rounded");
    }
    for (int e = 1; e <= fillet.NbEdges(1); ++e) {
      for (const TopoDS_Shape& made : fillet.Generated(fillet.Edge(1, e))) {
        if (made.ShapeType() == TopAbs_FACE) {
          result.roundings.emplace_back(raw_surface(made), static_cast<int>(i));
        }
      }
    }
    blocks.push_back(solids_of(fillet.Shape()).front());
    told(words + ": its block rounded");
  }

  // The blocks' common part, the two sides at the bend first. A side whose common
  // the kernel does not give waits for the others.
  std::string tries;
  TopoDS_Shape common = common_of(blocks[beside[0]], blocks[beside[1]], inside, thin, tries);
  if (common.IsNull()) {
    return failed("the two long sides' blocks have no common part: " + tries);
  }
  std::vector<std::size_t> waiting;
  for (std::size_t i = 0; i < sides.size(); ++i) {
    if (i != beside[0] && i != beside[1]) {
      waiting.push_back(i);
    }
  }
  while (!waiting.empty()) {
    const std::size_t count = waiting.size();
    for (auto it = waiting.begin(); it != waiting.end();) {
      const TopoDS_Shape with = common_of(common, blocks[*it], inside, thin, tries);
      if (with.IsNull()) {
        ++it;
      } else {
        common = with;
        it = waiting.erase(it);
      }
    }
    if (waiting.size() == count) {
      return failed("the block of side " + std::to_string(waiting.front() + 1) +
                    " has no common part with the others: " + tries);
    }
  }
  told("the blocks' common part");

  // The gate, wider than the wedge and higher than its part above the cut.
  constexpr int kHeights = 12;
  std::array<NCollection_Array1<gp_Pnt>, 2> lines{NCollection_Array1<gp_Pnt>(1, kHeights),
                                                  NCollection_Array1<gp_Pnt>(1, kHeights)};
  gp_Pnt in_bend; // between the bend's two beginnings, under the face
  for (int h = 1; h <= kHeights; ++h) {
    const double low = cut - radius, high = frame->high[2] + radius;
    const double height = low + (high - low) * (h - 1) / (kHeights - 1);
    std::array<gp_Pnt, 2> at;
    for (std::size_t k = 0; k < 2; ++k) {
      const Wall& wall = walls[beside[k]];
      const double along = wall.bend_at[k == 0 ? 1 : 0];
      double b[4] = {};
      wall.surface->Bounds(b[0], b[1], b[2], b[3]);
      const auto point = [&](double across) {
        return wall.along_u ? wall.surface->Value(along, across) : wall.surface->Value(across, along);
      };
      double under_it = wall.along_u ? b[2] : b[0], over_it = wall.along_u ? b[3] : b[1];
      if (frame->at(point(under_it), 2) > frame->at(point(over_it), 2)) {
        std::swap(under_it, over_it);
      }
      if (frame->at(point(under_it), 2) > height || frame->at(point(over_it), 2) < height) {
        return failed("a wall that does not reach past the roundings where the bend begins");
      }
      for (int i = 0; i < 60; ++i) {
        const double c = 0.5 * (under_it + over_it);
        (frame->at(point(c), 2) < height ? under_it : over_it) = c;
      }
      at[k] = point(under_it);
    }
    const gp_Vec over(at[0], at[1]);
    if (over.Magnitude() < 1.0e-6 || over.Magnitude() > 2.0 * radius) {
      return failed("no narrow bend between the two long sides");
    }
    if (height > cut && height < frame->low[2]) {
      in_bend = at[0].Translated(0.5 * over);
    }
    lines[0](h) = at[0].Translated(over.Normalized() * (-2.0 * radius));
    lines[1](h) = at[1].Translated(over.Normalized() * (2.0 * radius));
  }
  if (!holds_point(own, in_bend)) {
    return failed("a bend round a gap, not round material");
  }
  const occ::handle<Geom_BSplineCurve> left = GeomAPI_PointsToBSpline(lines[0], 3, 8, GeomAbs_C2, 1.0e-7).Curve();
  const occ::handle<Geom_BSplineCurve> right = GeomAPI_PointsToBSpline(lines[1], 3, 8, GeomAbs_C2, 1.0e-7).Curve();
  const SurfaceHandle gate_surface = GeomFill::Surface(left, right);
  const TopoDS_Face gate = BRepBuilderAPI_MakeFace(gate_surface, 1.0e-7).Face();

  // The wide part from the blocks, down to the cut.
  const TopoDS_Shape slab =
      BRepPrimAPI_MakeBox(
          gp_Ax2(frame->point(frame->low[0] - 2.0 * margin, frame->low[1] - 2.0 * margin, cut), frame->z, frame->x),
          extent[0] + 2.0 * margin, extent[1] + 2.0 * margin, extent[2] + margin)
          .Shape();
  common = common_of(common, slab, inside, thin, tries);
  if (common.IsNull()) {
    return failed("the blocks' common part is not cut at the plane: " + tries);
  }
  const std::vector<TopoDS_Shape> parts = pieces_of(common, gate);
  const auto wide_part =
      std::find_if(parts.begin(), parts.end(), [&](const TopoDS_Shape& s) { return holds_point(s, inside); });
  std::vector<TopoDS_Shape> halves = pieces_of(own, gate);
  if (wide_part == parts.end() || halves.size() != 2 ||
      holds_point(halves[0], inside) == holds_point(halves[1], inside)) {
    return failed("the gate does not divide the wedge where its bend begins");
  }
  if (holds_point(halves[1], inside)) {
    std::swap(halves[0], halves[1]);
  }
  const TopoDS_Shape wide = *wide_part;
  if (!(volume_of(wide) < volume_of(halves[0]))) {
    return failed("the blocks take nothing away");
  }
  on_own_surface(wide, top_surface, face);
  for (std::size_t i = 0; i < sides.size(); ++i) {
    on_own_surface(wide, walls[i].surface, sides[i].wall);
  }

  // The nose from the body.
  TopoDS_Shape nose = halves[1];
  for (const std::size_t i : beside) {
    double fuzzy = 0.0;
    nose = nose_in(nose, blocks[i], radius, fuzzy);
    if (nose.IsNull()) {
      return failed("the bend is not cut by the rounding of side " + std::to_string(i + 1));
    }
    told("the bend cut by the rounding of side " + std::to_string(i + 1) + ", fuzzy " + number(fuzzy));
  }

  rest.push_back(nose);
  const TopoDS_Shape whole = joined(wide, rest);
  if (whole.IsNull()) {
    return failed("the rounded part, the bend and the body under them do not join");
  }

  // The faces the plane and the gate divided, one again; all else stays as it is.
  ShapeUpgrade_UnifySameDomain unify(whole, true, true, false);
  const double beside_it = 1.0e-3 * radius;
  const auto divides = [&](const gp_Pnt& p) {
    if (std::abs(frame->at(p, 2) - cut) <= beside_it) {
      return true;
    }
    const GeomAPI_ProjectPointOnSurf foot(p, gate_surface);
    return foot.NbPoints() > 0 && foot.LowerDistance() <= beside_it;
  };
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(whole, TopAbs_EDGE, edges);
  for (int e = 1; e <= edges.Extent(); ++e) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges(e)));
    const double a = curve.FirstParameter(), b = curve.LastParameter();
    if (!divides(curve.Value(0.5 * (a + b))) || !divides(curve.Value(a + 0.2 * (b - a)))) {
      unify.KeepShape(edges(e));
    }
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(whole, TopAbs_VERTEX, vertices);
  for (int v = 1; v <= vertices.Extent(); ++v) {
    if (!divides(BRep_Tool::Pnt(TopoDS::Vertex(vertices(v))))) {
      unify.KeepShape(vertices(v));
    }
  }
  unify.Build();
  const std::vector<TopoDS_Shape> solids = solids_of(unify.Shape());
  if (solids.size() != 1 || !BRepCheck_Analyzer(solids[0]).IsValid() ||
      std::abs(volume_of(solids[0]) - volume_of(whole)) > 1.0e-6 * volume_of(whole)) {
    return failed("the joined body is not one valid solid");
  }
  if (slivers_of(solids[0], thin) > slivers_of(body, thin)) {
    return failed("a sliver is left");
  }
  for (std::size_t i = 0; i < sides.size(); ++i) {
    bool found = false;
    for (TopExp_Explorer x(solids[0], TopAbs_FACE); x.More() && !found; x.Next()) {
      const SurfaceHandle surface = raw_surface(x.Current());
      found = std::any_of(result.roundings.begin(), result.roundings.end(), [&](const auto& rounding) {
        return rounding.first == surface && rounding.second == static_cast<int>(i);
      });
    }
    if (!found) {
      return failed("no rounding of side " + std::to_string(i + 1) + " is left");
    }
  }
  result.shape = solids[0];
  return result;
}

} // namespace mitcad::geometry::detail
