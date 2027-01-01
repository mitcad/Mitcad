// SPDX-License-Identifier: MIT
#include "held_solids.hpp"

#include <algorithm>
#include <atomic>
#include <cstddef>
#include <iterator>
#include <memory>
#include <optional>
#include <utility>

#include <BRepBndLib.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopAbs_State.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/cancel.hpp"

namespace mitcad::geometry::detail {
namespace {

// A point this near a solid's boundary lies on it (mm).
constexpr double kOnBoundary = 1.0e-6;

// The points of a face are the middles of the cells of a grid of kGrid by
// kGrid over its parameters, taken kStride cells on each time (no common
// divisor with their number), so that the first few lie all over the face.
constexpr int kGrid = 5;
constexpr int kStride = 7;

// How far below a face a point is taken: this share of the solid's shortest
// extent, and where that is not inside the solid (a thin or a slanted one),
// a kDepthStep-th of it, kDepths times at most.
constexpr double kDepth = 0.05;
constexpr double kDepthStep = 5.0;
constexpr int kDepths = 4;

// The points of a solid that are looked at, those of them inside it, and those
// in none of the other shapes and not in the union after which it is left out;
// and how many of these it takes at least.
constexpr int kLooked = 400;
constexpr int kInside = 64;
constexpr int kUnheld = 8;
constexpr int kLeastUnheld = 2;

// The points inside a solid that are asked for a lost part of it: so many of
// each face that the union changed, and so many at least.
constexpr std::size_t kAskedOfFace = 4;
constexpr std::size_t kLeastAsked = 16;

// How far beside a face the points are taken that tell whether it lies inside
// a union (mm): the least well past kOnBoundary, the most as far as the fuzzy
// unions of a wrong one may move a face.
constexpr double kBeside[] = {1.0e-5, 1.0e-4, 1.0e-3};

// How far aside of such a point it is asked whether the two bodies part there
// (mm), and the least height at which a point in the slit between them is
// looked for, twice as high each time: well past kOnBoundary on both of the
// slit's sides. Two faces that touch along a line are s * s / 2R apart at the
// distance s from it: a slit of 4e-6 mm is found on radii R up to 3000 mm.
constexpr double kAside[] = {2.5e-3, 5.0e-3, 1.0e-2, 2.0e-2, 4.0e-2, 8.0e-2, 0.16};
constexpr double kSlit = 2.0e-6;

std::atomic<std::size_t> classified_points{0};

using Told = analysis::SolidLines::Told;

// What the lines tell of the point; nothing where the kernel fails on them.
Told told_by(analysis::SolidLines& lines, const gp_Pnt& point, double on) {
  try {
    return lines.told(point, on);
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    return Told::Nothing;
  }
}

// One solid, asked whether points lie inside it.
class OwnSolid {
public:
  explicit OwnSolid(const TopoDS_Shape& solid) : m_solid(solid), m_lines(solid) {}

  // By lines, and by the classifier only where none tells. A line can miss two
  // crossings of a free-form face, so what follows from the point being inside
  // needs `surely_encloses` too where it makes a result wrong.
  bool encloses(const gp_Pnt& point) {
    const Told told = told_by(m_lines, point, Precision::Confusion());
    return told == Told::Nothing ? surely_encloses(point) : told == Told::Inside;
  }

  bool surely_encloses(const gp_Pnt& point) {
    classified_points.fetch_add(1, std::memory_order_relaxed);
    classifier().Perform(point, Precision::Confusion());
    return classifier().State() == TopAbs_IN;
  }

  // Turned inside out: what is inside it cannot be told.
  bool turned() {
    classifier().PerformInfinitePoint(Precision::Confusion());
    return classifier().State() != TopAbs_OUT;
  }

private:
  BRepClass3d_SolidClassifier& classifier() {
    if (!m_classifier) {
      m_classifier = std::make_unique<BRepClass3d_SolidClassifier>(m_solid);
    }
    return *m_classifier;
  }

  TopoDS_Shape m_solid;
  analysis::SolidLines m_lines;
  std::unique_ptr<BRepClass3d_SolidClassifier> m_classifier;
};

// A point of a face and the face's unit normal there.
struct OnFace {
  gp_Pnt point;
  gp_Vec outward;
};

// The face's point at (u, v); none where (u, v) is not in the face or the face
// has no normal there.
std::optional<OnFace> on_face(const TopoDS_Face& face, double u, double v) {
  if (BRepClass_FaceClassifier(face, gp_Pnt2d(u, v), Precision::PConfusion()).State() != TopAbs_IN) {
    return std::nullopt;
  }
  gp_Pnt on;
  gp_Vec outward;
  BRepGProp_Face(face).Normal(u, v, on, outward);
  const double length = outward.Magnitude();
  if (length <= 1.0e-12) {
    return std::nullopt; // (a pole of the face has no normal)
  }
  return OnFace{on, outward / length};
}

// The middle of the cell `cell` of a grid of `grid` by `grid` on the face
// (on_face).
std::optional<OnFace> on_cell(const TopoDS_Face& face, int cell, int grid = kGrid) {
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  return on_face(face, u1 + (u2 - u1) * (cell % grid + 0.5) / grid, v1 + (v2 - v1) * (cell / grid + 0.5) / grid);
}

// The point below the middle of the grid's cell `cell` on the face, inside the
// solid `own`; none where the middle is not in the face or no depth is inside.
std::optional<gp_Pnt> below_cell(const TopoDS_Face& face, int cell, const std::vector<double>& depths,
                                 OwnSolid& own) {
  const std::optional<OnFace> on = on_cell(face, cell);
  if (!on) {
    return std::nullopt;
  }
  for (const double depth : depths) {
    const gp_Pnt point = on->point.Translated(on->outward * -depth);
    if (own.encloses(point)) {
      return point;
    }
  }
  return std::nullopt;
}

// How far below the faces of the solid its points are taken, the first choice
// first; none for a solid without a box. (Farther than the union may have
// moved a face, `reach`.)
std::vector<double> depths_in(const TopoDS_Shape& solid, double reach) {
  Bnd_Box box;
  BRepBndLib::Add(solid, box, false);
  if (box.IsVoid() || box.IsOpen()) {
    return {};
  }
  const gp_Pnt low = box.CornerMin();
  const gp_Pnt high = box.CornerMax();
  const double shortest = std::min({high.X() - low.X(), high.Y() - low.Y(), high.Z() - low.Z()});
  const double least = 2.0 * std::max(reach, kOnBoundary);
  std::vector<double> depths;
  for (double depth = std::max(least, kDepth * shortest);
       depth >= least && depths.size() < static_cast<std::size_t>(kDepths); depth /= kDepthStep) {
    depths.push_back(depth);
  }
  return depths;
}

bool solid_left_out(const TopoDS_Shape& solid, const std::function<bool(const gp_Pnt&)>& elsewhere,
                    HeldSolids& result, double reach) {
  const std::vector<double> depths = depths_in(solid, reach);
  if (depths.empty()) {
    return false;
  }
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    faces.push_back(TopoDS::Face(it.Current()));
  }
  OwnSolid own(solid);
  int looked = 0;
  int inside = 0;
  int unheld = 0;
  for (int k = 0; k < kGrid * kGrid; ++k) {
    const int cell = (k * kStride) % (kGrid * kGrid);
    for (const TopoDS_Face& face : faces) {
      if (looked >= kLooked || inside >= kInside) {
        return unheld >= kLeastUnheld;
      }
      ++looked;
      throw_if_cancelled();
      const std::optional<gp_Pnt> point = below_cell(face, cell, depths, own);
      if (!point) {
        continue;
      }
      ++inside;
      if (elsewhere(*point)) {
        continue;
      }
      if (result.holds(*point)) {
        return false;
      }
      if (own.surely_encloses(*point) && ++unheld >= kUnheld) {
        return true;
      }
    }
  }
  return unheld >= kLeastUnheld;
}

// Whether two points of the solid lie farther than `reach` from the result
// (loses_part). `copy`: the solid as the union was given it. `lacking`: gets
// those points.
bool solid_loses_part(const TopoDS_Shape& solid, const TopoDS_Shape& copy, const ShapeMap& kept, HeldSolids& result,
                      double reach, std::vector<gp_Pnt>* lacking) {
  std::vector<TopoDS_Face> faces;
  TopExp_Explorer given(copy, TopAbs_FACE);
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More() && given.More(); it.Next(), given.Next()) {
    if (!kept.Contains(given.Current())) {
      faces.push_back(TopoDS::Face(it.Current()));
    }
  }
  const std::vector<double> depths = depths_in(solid, reach);
  if (faces.empty() || depths.empty()) {
    return false;
  }
  OwnSolid own(solid);
  if (own.turned()) {
    return false;
  }
  const std::size_t most = std::max(kLeastAsked, kAskedOfFace * faces.size());
  int looked = 0;
  std::size_t inside = 0;
  std::vector<gp_Pnt> unheld;
  for (int k = 0; k < kGrid * kGrid; ++k) {
    for (const TopoDS_Face& face : faces) {
      if (looked >= kLooked || inside >= most) {
        return false;
      }
      ++looked;
      throw_if_cancelled();
      const std::optional<gp_Pnt> point = below_cell(face, (k * kStride) % (kGrid * kGrid), depths, own);
      if (!point) {
        continue;
      }
      ++inside;
      if (result.holds(*point, reach) || !own.surely_encloses(*point)) {
        continue;
      }
      unheld.push_back(*point);
      if (unheld.size() >= static_cast<std::size_t>(kLeastUnheld)) {
        if (lacking != nullptr) {
          *lacking = unheld;
        }
        return true;
      }
    }
  }
  return false;
}

// The faces that may lie inside the shape: those at an edge of three or more
// faces, those at an edge that no second face shares, those that are in it
// twice (once for either side), and those marked as internal.
std::vector<TopoDS_Face> doubtful_faces(const TopoDS_Shape& shape) {
  ShapeMap found;
  ShapeMap seen;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    if (it.Current().Orientation() == TopAbs_INTERNAL || seen.Contains(it.Current())) {
      found.Add(it.Current());
    }
    seen.Add(it.Current());
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> at_edges;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, at_edges);
  for (int i = 1; i <= at_edges.Extent(); ++i) {
    const int uses = at_edges.FindFromIndex(i).Extent();
    if (uses == 0 || uses == 2 || BRep_Tool::Degenerated(TopoDS::Edge(at_edges.FindKey(i)))) {
      continue;
    }
    ShapeMap faces; // (a face that uses the edge twice is listed twice)
    for (const TopoDS_Shape& face : at_edges.FindFromIndex(i)) {
      faces.Add(face);
    }
    for (int k = 1; (uses == 1 || faces.Extent() > 2) && k <= faces.Extent(); ++k) {
      found.Add(faces(k));
    }
  }
  std::vector<TopoDS_Face> out;
  for (int i = 1; i <= found.Extent(); ++i) {
    out.push_back(TopoDS::Face(found(i)));
  }
  return out;
}

// Whether the two bodies on either side of the face only touch each other at
// its point: a slit no higher than the farthest of kBeside opens between them
// on both sides of it. A flat rib whose narrow face is tangent to a funnel's
// wall touches it along a line. The kernel takes the band where the two are
// nearer than its tolerance, some thousandths of a millimetre wide, for a face
// they share, but the bodies have no more than the line in common.
bool only_touches(const OnFace& on, std::vector<HeldSolids>& held) {
  const auto enclosed = [&held](const gp_Pnt& point) {
    return std::any_of(held.begin(), held.end(), [&point](HeldSolids& solids) { return solids.encloses(point); });
  };
  const auto in_slit = [&held](const gp_Pnt& point) {
    return std::none_of(held.begin(), held.end(), [&point](HeldSolids& solids) { return solids.holds(point); });
  };
  const double farthest = *std::rbegin(kBeside);
  const auto parts_towards = [&](const gp_Vec& way) {
    for (const double aside : kAside) {
      throw_if_cancelled();
      const gp_Pnt there = on.point.Translated(way * aside);
      if (!enclosed(there.Translated(on.outward * farthest)) || !enclosed(there.Translated(on.outward * -farthest))) {
        return false; // (past the end of a body: no slit)
      }
      for (double height = kSlit; height < farthest; height *= 2.0) {
        if (in_slit(there.Translated(on.outward * height)) || in_slit(there.Translated(on.outward * -height))) {
          return true;
        }
      }
    }
    return false;
  };
  // (Of two ways square to each other one runs at least half across the line.)
  const gp_Ax2 frame(on.point, gp_Dir(on.outward));
  for (const gp_Dir& along : {frame.XDirection(), frame.YDirection()}) {
    const gp_Vec way(along);
    if (parts_towards(way) && parts_towards(way.Reversed())) {
      return true;
    }
  }
  return false;
}

// Whether the face has a point with material on both sides, at every distance
// of kBeside, where the bodies do more than touch (only_touches). The points
// are those of the grid, and for a face so narrow or bent that none of them is
// on it, those of a grid kGrid times as fine.
bool lies_inside(const TopoDS_Face& face, std::vector<HeldSolids>& held) {
  const auto enclosed = [&held](const gp_Pnt& point) {
    return std::any_of(held.begin(), held.end(), [&point](HeldSolids& solids) { return solids.encloses(point); });
  };
  for (const int grid : {kGrid, kGrid * kGrid}) {
    bool any = false;
    for (int k = 0; k < grid * grid; ++k) {
      throw_if_cancelled();
      const std::optional<OnFace> on = on_cell(face, (k * kStride) % (grid * grid), grid);
      any = any || on.has_value();
      if (on && std::all_of(std::begin(kBeside), std::end(kBeside), [&](double beside) {
            return enclosed(on->point.Translated(on->outward * beside)) &&
                   enclosed(on->point.Translated(on->outward * -beside));
          }) &&
          !only_touches(*on, held)) {
        return true;
      }
    }
    if (any) {
      return false;
    }
  }
  return false;
}

// Whether the face lies inside the shapes (lies_inside).
bool is_inside(const TopoDS_Face& face, std::vector<HeldSolids>& held) {
  // (A face the kernel fails on is not taken for one inside.)
  try {
    return lies_inside(face, held);
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    return false;
  }
}

// Whether one of the faces lies inside the shapes.
bool any_inside(const std::vector<TopoDS_Face>& faces, std::vector<HeldSolids>& held) {
  return std::any_of(faces.begin(), faces.end(), [&held](const TopoDS_Face& face) { return is_inside(face, held); });
}

std::vector<HeldSolids> held_of(const std::vector<TopoDS_Shape>& shapes) {
  std::vector<HeldSolids> held;
  held.reserve(shapes.size());
  for (const TopoDS_Shape& shape : shapes) {
    held.emplace_back(shape);
  }
  return held;
}

// The compound, solid or shell without the faces, all else in it as it is; a
// shell of nothing else is left out. (Its parts have no location of their own,
// as in every result of a boolean operation: a face of a moved part would not
// be found, and stay.)
TopoDS_Shape without_faces(const TopoDS_Shape& shape, const ShapeMap& faces) {
  const TopoDS_Shape plain = shape.Located(TopLoc_Location()).Oriented(TopAbs_FORWARD);
  TopoDS_Shape copy = plain.EmptyCopied();
  BRep_Builder builder;
  for (TopoDS_Iterator it(plain, false, false); it.More(); it.Next()) {
    const TopoDS_Shape& part = it.Value();
    if (part.ShapeType() == TopAbs_FACE) {
      if (!faces.Contains(part)) {
        builder.Add(copy, part);
      }
    } else if (part.ShapeType() < TopAbs_FACE) {
      const TopoDS_Shape rest = without_faces(part, faces);
      if (part.ShapeType() != TopAbs_SHELL || TopoDS_Iterator(rest).More()) {
        builder.Add(copy, rest);
      }
    } else {
      builder.Add(copy, part);
    }
  }
  copy.Closed(plain.ShapeType() == TopAbs_SHELL ? BRep_Tool::IsClosed(copy) : plain.Closed());
  return copy.Located(shape.Location()).Oriented(shape.Orientation());
}

} // namespace

void HeldSolids::add(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    Part part;
    part.solid = it.Current();
    // (Of the surfaces: a triangulation's box can be smaller.)
    BRepBndLib::Add(part.solid, part.box, false);
    part.box.Enlarge(kOnBoundary);
    m_parts.push_back(std::move(part));
  }
}

bool HeldSolids::holds(const gp_Pnt& point, double on) {
  Bnd_Box near_point;
  near_point.Add(point);
  near_point.Enlarge(on);
  for (Part& part : m_parts) {
    if (part.box.IsVoid() || part.box.IsOut(near_point)) {
      continue;
    }
    throw_if_cancelled();
    try {
      if (!part.lines) {
        part.lines.emplace(part.solid);
      }
      // (Near: a face no farther than `on` along the line.)
      const Told told = told_by(*part.lines, point, on);
      if (told == Told::Inside || told == Told::Near) {
        return true;
      }
      if (!part.classifier) {
        part.classifier = std::make_unique<BRepClass3d_SolidClassifier>(part.solid);
      }
      classified_points.fetch_add(1, std::memory_order_relaxed);
      part.classifier->Perform(point, on);
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const Standard_Failure&) {
      return true;
    }
    if (part.classifier->State() != TopAbs_OUT) {
      return true;
    }
  }
  return false;
}

bool HeldSolids::encloses(const gp_Pnt& point) {
  for (Part& part : m_parts) {
    if (part.box.IsVoid() || part.box.IsOut(point)) {
      continue;
    }
    throw_if_cancelled();
    try {
      if (!part.classifier) {
        part.classifier = std::make_unique<BRepClass3d_SolidClassifier>(part.solid);
      }
      if (!part.turned) {
        part.classifier->PerformInfinitePoint(Precision::Confusion());
        part.turned = part.classifier->State() != TopAbs_OUT;
      }
      if (*part.turned) {
        continue;
      }
      part.classifier->Perform(point, kOnBoundary);
      if (part.classifier->State() == TopAbs_IN) {
        return true;
      }
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const Standard_Failure&) {
      continue;
    }
  }
  return false;
}

std::size_t points_classified() { return classified_points.load(std::memory_order_relaxed); }

bool leaves_out(const TopoDS_Shape& shape, const std::function<bool(const gp_Pnt&)>& elsewhere, HeldSolids& result,
                double reach) {
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    // (A solid the kernel fails on is not taken for left out.)
    try {
      if (solid_left_out(it.Current(), elsewhere, result, reach)) {
        return true;
      }
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const Standard_Failure&) {
      continue;
    }
  }
  return false;
}

bool loses_part(const TopoDS_Shape& shape, const TopoDS_Shape& copy, const ShapeMap& kept, HeldSolids& result,
                double reach, std::vector<gp_Pnt>* lacking) {
  // (Where an imported body's own faces meet only within its tolerances, the
  // union may leave out as much.)
  const double loose = std::max(reach, 2.0 * BRep_Tool::MaxTolerance(shape, TopAbs_VERTEX));
  TopExp_Explorer given(copy, TopAbs_SOLID);
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More() && given.More(); it.Next(), given.Next()) {
    // (A solid the kernel fails on is not taken for cut short.)
    try {
      if (solid_loses_part(it.Current(), given.Current(), kept, result, loose, lacking)) {
        return true;
      }
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const Standard_Failure&) {
      continue;
    }
  }
  return false;
}

bool has_inner_faces(const TopoDS_Shape& result, const std::vector<TopoDS_Shape>& shapes) {
  const std::vector<TopoDS_Face> faces = doubtful_faces(result);
  if (faces.empty()) {
    return false;
  }
  std::vector<HeldSolids> held = held_of(shapes);
  if (!any_inside(faces, held)) {
    return false;
  }
  // (A body given with such a face keeps it in every union.)
  return std::none_of(shapes.begin(), shapes.end(), [](const TopoDS_Shape& shape) {
    std::vector<HeldSolids> own;
    own.emplace_back(shape);
    return any_inside(doubtful_faces(shape), own);
  });
}

std::optional<TopoDS_Shape> without_inner_faces(const TopoDS_Shape& result, const std::vector<TopoDS_Shape>& shapes) {
  std::vector<HeldSolids> held = held_of(shapes);
  TopoDS_Shape rest = result;
  ShapeMap asked; // (each face once, so that this ends)
  ShapeMap taken;
  while (true) {
    ShapeMap inner;
    for (const TopoDS_Face& face : doubtful_faces(rest)) {
      if (asked.Contains(face)) {
        continue;
      }
      asked.Add(face);
      if (is_inside(face, held)) {
        inner.Add(face);
        taken.Add(face);
      }
    }
    if (inner.IsEmpty()) {
      break;
    }
    // (What hung on these faces alone now has an edge of one face.)
    rest = without_faces(rest, inner);
  }
  if (taken.IsEmpty()) {
    return std::nullopt;
  }
  for (TopExp_Explorer it(rest, TopAbs_FACE); it.More(); it.Next()) {
    if (taken.Contains(it.Current())) {
      return std::nullopt; // (of a part with a location: without_faces)
    }
  }
  for (TopExp_Explorer it(rest, TopAbs_SHELL); it.More(); it.Next()) {
    if (!BRep_Tool::IsClosed(it.Current())) {
      return std::nullopt;
    }
  }
  return rest;
}

} // namespace mitcad::geometry::detail
