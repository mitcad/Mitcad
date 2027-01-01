// SPDX-License-Identifier: MIT
#include "shell_cavity.hpp"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <functional>
#include <limits>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <set>
#include <stdexcept>
#include <typeinfo>
#include <utility>
#include <vector>

#include <BOPAlgo_Alerts.hxx>
#include <BOPAlgo_BOP.hxx>
#include <BOPAlgo_MakerVolume.hxx>
#include <BOPDS_DS.hxx>
#include <BOPTools_AlgoTools.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepOffset.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepOffset_Status.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BndLib_AddSurface.hxx>
#include <Bnd_Box.hxx>
#include <ChFi3d.hxx>
#include <ChFiDS_TypeOfConcavity.hxx>
#include <ElCLib.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomConvert.hxx>
#include <GeomLProp_SLProps.hxx>
#include <GeomLib.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BoundedSurface.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <IntCurvesFace_ShapeIntersector.hxx>
#include <IntTools_Context.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <OSD_Exception.hxx>
#include <OSD_Signal.hxx>
#include <Precision.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Sphere.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "measured_distance.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/naming.hpp"
#include "surface_ends.hpp"
#include "union_groups.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

constexpr double kTolerance = 1.0e-6;
// Where a ray from a face starts to count (past the face itself).
constexpr double kRayStart = 1.0e-4;
// Samples per face along each parameter.
constexpr int kSamples = 5;
// At most this many points between faces nearer than twice the wall are
// classified against an open shell's wall (open_wall_crossing_error), so that the
// check stays cheap on large bodies.
constexpr int kMostWallChecks = 256;

using History = occ::handle<BRepTools_History>;

// A point inside a face and the face's normal there, out of the material.
struct Sample {
  gp_Pnt point;
  gp_Dir normal;
};

// Calls `visit` with the samples of a face, `count` along each parameter, in
// turn until it returns false (a check that one sample decides does not
// classify the others, mitcad#7190).
template <class Visit>
void visit_samples(const TopoDS_Face& face, int count, Visit&& visit) {
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const BRepAdaptor_Surface surface(face, false);
  const double tolerance = BRep_Tool::Tolerance(face);
  BRepClass_FaceClassifier classifier;
  for (int i = 0; i < count; ++i) {
    for (int j = 0; j < count; ++j) {
      const double u = u1 + (u2 - u1) * (i + 0.5) / count;
      const double v = v1 + (v2 - v1) * (j + 0.5) / count;
      classifier.Perform(face, gp_Pnt2d(u, v), tolerance);
      if (classifier.State() != TopAbs_IN) {
        continue;
      }
      gp_Pnt point;
      gp_Vec du, dv;
      surface.D1(u, v, point, du, dv);
      const gp_Vec normal = du.Crossed(dv);
      if (normal.Magnitude() < 1.0e-12) {
        continue;
      }
      gp_Dir out_of_material(normal);
      if (face.Orientation() == TopAbs_REVERSED) {
        out_of_material.Reverse();
      }
      if (!visit(Sample{point, out_of_material})) {
        return;
      }
    }
  }
}

// `count` along each parameter.
std::vector<Sample> samples(const TopoDS_Face& face, int count = kSamples) {
  std::vector<Sample> out;
  visit_samples(face, count, [&](const Sample& sample) {
    out.push_back(sample);
    return true;
  });
  return out;
}

// Samples along each parameter where the usual grid over a face's bounds
// misses the face (mitcad#5367): a step 1.5 wide round the foot of a loft
// standing on a plate 51 across gets none of a 5 by 5 grid, 22 of a 15 by
// 15 one; the finest grid for a face narrower still.
constexpr int kNarrowFaceSamples = 15;
constexpr int kNarrowestFaceSamples = 45;

// The usual samples of a face, or those of a denser grid where the usual
// one misses it (a narrow ring or strip), so that the face is measured
// rather than left out (mitcad#5367: the plate's step under a removed face
// nearer than the wall went unmeasured, the removed faces went out by too
// little, and the step's offset came to lie in the moved removed face's
// plane). Empty only for a face no grid finds.
std::vector<Sample> samples_even_narrow(const TopoDS_Face& face) {
  std::vector<Sample> out = samples(face);
  if (out.empty()) {
    out = samples(face, kNarrowFaceSamples);
  }
  if (out.empty()) {
    out = samples(face, kNarrowestFaceSamples);
  }
  return out;
}

// The faces a ray into a body's material meets first.
class Rays {
public:
  explicit Rays(const Shape& body) : m_body(body) { m_hits.Load(body.occt(), 1.0e-7); }

  // The face (index into the body) the ray from the sample into the
  // material meets first within `reach`, and how far it is.
  std::optional<std::pair<int, double>> first(const Sample& sample, double reach) {
    m_hits.Perform(gp_Lin(sample.point, sample.normal.Reversed()), kRayStart, reach);
    std::optional<std::pair<int, double>> nearest;
    for (int i = 1; i <= m_hits.NbPnt(); ++i) {
      const double distance = m_hits.WParameter(i);
      const int face = m_body.face_index(m_hits.Face(i));
      if (face >= 0 && distance > kRayStart && (!nearest || distance < nearest->second)) {
        nearest = std::make_pair(face, distance);
      }
    }
    return nearest;
  }

private:
  const Shape& m_body;
  IntCurvesFace_ShapeIntersector m_hits;
};

// How thin the body is under its faces, measured along their normals.
struct Thinness {
  // Kept planar faces facing each other no further apart than twice the
  // wall: the plates between them stay solid.
  std::vector<std::pair<int, int>> pairs;
  // Other kept faces no further than twice the wall from a kept face across
  // the body under at least half of them (curved or tapered parts, mitcad#1237):
  // the parts they belong to stay solid.
  std::set<int> thin;
  // Kept faces no further from a removed face than the wall everywhere:
  // their offset lies past it.
  std::set<int> under_removed;
  // How far the removed faces go out: past every kept face's offset.
  double push = 0.0;
};

Thinness thinness(const Shape& body, const std::set<int>& removed, double thickness) {
  Thinness thin;
  const double margin = 0.25 * thickness;
  thin.push = margin;
  // (mitcad#5367) Where the kernel cannot load the body's faces for the
  // rays, the trace says so before the failure ends the cavity.
  std::optional<Rays> loaded;
  try {
    loaded.emplace(body);
  } catch (const Standard_Failure& failure) {
    shell_trace(std::string("cavity: the body's faces could not be loaded for measuring (the kernel raised ") +
                typeid(failure).name() + ": " + failure.what() + ")");
    throw;
  }
  Rays& rays = *loaded;
  for (int f = 0; f < body.face_count(); ++f) {
    if (removed.count(f) > 0) {
      continue;
    }
    const std::optional<gp_Pln> plane = face_plane(body.face(f));
    bool all_under_removed = true;
    int count = 0;
    int across = 0;
    // (mitcad#5367) A narrow face the usual grid misses measured on a denser
    // one: a step nearer a removed face than the wall lies under it.
    // A face whose points the geometry kernel cannot sample is left
    // unmeasured, as a face no grid finds, rather than ending the cavity:
    // on a reporter's body (a plate, a loft and a ball joined) the kernel
    // raised a null object while measuring, and every cavity way failed
    // before it started. The trace names the face.
    std::vector<Sample> face_samples;
    try {
      face_samples = samples_even_narrow(body.face(f));
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const Standard_Failure& failure) {
      shell_trace("cavity: the points of " + primary_name(body, f) + " could not be sampled (the kernel raised " +
                  typeid(failure).name() + ": " + failure.what() + "); the face is not measured");
      continue;
    }
    for (const Sample& sample : face_samples) {
      ++count;
      std::optional<std::pair<int, double>> hit;
      try {
        hit = rays.first(sample, 2 * thickness + 10 * kTolerance);
      } catch (const Cancelled&) {
        throw;
      } catch (const Standard_OutOfMemory&) {
        throw;
      } catch (const Standard_Failure& failure) {
        // (The same for a ray the kernel cannot follow: that point meets
        // nothing.)
        shell_trace("cavity: a ray into the body from " + primary_name(body, f) + " could not be followed (the "
                    "kernel raised " + typeid(failure).name() + ": " + failure.what() + ")");
      }
      if (!hit) {
        all_under_removed = false;
        continue;
      }
      const auto [g, distance] = *hit;
      if (removed.count(g) > 0) {
        if (distance <= thickness + kTolerance) {
          thin.push = std::max(thin.push, thickness + margin - distance + margin);
        } else {
          all_under_removed = false;
        }
        continue;
      }
      all_under_removed = false;
      const std::optional<gp_Pln> other = plane && g != f ? face_plane(body.face(g)) : std::nullopt;
      if (other && plane->Axis().Direction().Dot(other->Axis().Direction()) < -1.0 + 1.0e-9) {
        const std::pair<int, int> pair = std::minmax(f, g);
        if (std::find(thin.pairs.begin(), thin.pairs.end(), pair) == thin.pairs.end()) {
          thin.pairs.push_back(pair);
        }
      } else {
        ++across;
      }
    }
    if (count > 0 && all_under_removed) {
      thin.under_removed.insert(f);
    }
    if (count > 0 && 2 * across >= count) {
      thin.thin.insert(f);
    }
  }
  return thin;
}

// The face's normal out of the material where the edge runs along it, at
// the edge's middle.
std::optional<gp_Dir> normal_along(const TopoDS_Face& face, const TopoDS_Edge& edge) {
  double first = 0, last = 0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
  if (pcurve.IsNull()) {
    return std::nullopt;
  }
  const gp_Pnt2d uv = pcurve->Value((first + last) / 2);
  const BRepAdaptor_Surface surface(face, false);
  gp_Pnt point;
  gp_Vec du, dv;
  surface.D1(uv.X(), uv.Y(), point, du, dv);
  const gp_Vec normal = du.Crossed(dv);
  if (normal.Magnitude() < 1.0e-12) {
    return std::nullopt;
  }
  gp_Dir out_of_material(normal);
  if (face.Orientation() == TopAbs_REVERSED) {
    out_of_material.Reverse();
  }
  return out_of_material;
}

// How two faces meet along an edge.
enum class Crease { Convex, Concave, Smooth };

// How the faces turn at the edge's middle, from their normals and the edge's
// direction in the first face (the geometry kernel's local test, as OCCT
// types the edges it blends). Not from a point classified just off the edge
// (until mitcad#4522): where a face beside the edge is narrower than the
// probe's step (a boss whose side runs 0.00001 inside the outer edge of the
// face it stands on, the strip of that face between them), the point lies
// beyond that face, outside the body, and the boss's foot read as convex,
// so the part grown across it took the whole body.
Crease crease(const TopoDS_Edge& edge, const TopoDS_Face& a, const TopoDS_Face& b) {
  const std::optional<gp_Dir> na = normal_along(a, edge);
  const std::optional<gp_Dir> nb = normal_along(b, edge);
  if (!na || !nb || na->Angle(*nb) < 1.0e-2) {
    return Crease::Smooth;
  }
  ChFiDS_TypeOfConcavity type = ChFiDS_Other;
  try {
    OCC_CATCH_SIGNALS
    type = ChFi3d::DefineConnectType(edge, a, b, 1.0e-4, false);
  } catch (const Standard_Failure&) {
    return Crease::Smooth;
  }
  switch (type) {
  case ChFiDS_Concave:
    return Crease::Concave;
  case ChFiDS_Convex:
    return Crease::Convex;
  default:
    return Crease::Smooth;
  }
}

bool tighter_than(const TopoDS_Face& face, double radius);

// Whether every point of the face lies within `reach` of its boundary: a
// strip no wider than twice `reach` (a fin's top or end, a thread's crest or
// flank), not a face of the body beyond such a part (mitcad#2968). A face
// too small for its samples is narrow.
bool narrow(const TopoDS_Face& face, double reach) {
  BRep_Builder builder;
  TopoDS_Compound boundary;
  builder.MakeCompound(boundary);
  bool any = false;
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    if (!BRep_Tool::Degenerated(TopoDS::Edge(e.Current()))) {
      builder.Add(boundary, e.Current());
      any = true;
    }
  }
  if (!any) {
    return false;
  }
  for (const Sample& sample : samples(face)) {
    throw_if_cancelled();
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(sample.point).Vertex(), boundary);
    if (!distance.IsDone() || distance.NbSolution() == 0 || distance.Value() > reach + kTolerance) {
      return false;
    }
  }
  return true;
}

// The parts of the body the thin faces belong to: each grows from a thin
// face across the edges where it turns away from its neighbour (convex
// edges, and smooth ones into convex roundings) and into the other thin
// faces, not across the concave edges where the part stands on the rest of
// the body. Across a convex or smooth edge it grows only into a face no
// wider than twice the wall (`narrow` within `thickness`: a fin's top and
// ends, a thread's crests and the flanks beside them): the body's own faces
// beyond the part are not of it (mitcad#2968: a modelled thread running out
// through a hole's mouth grew from its flanks over the top face into every
// face the body's convex edges reach, and could not be taken away). A face
// so taken in that meets another of the part along a concave edge (the
// plane where a thread's groove stops) stands beside the part, not on it,
// and is left out. A part that reaches a removed face, or would take every
// kept face, is left out.
std::vector<std::vector<int>> thin_parts(const Shape& body, const std::set<int>& thin,
                                         const std::set<int>& removed, double thickness) {
  std::vector<std::vector<int>> parts;
  if (thin.empty()) {
    return parts;
  }
  const EdgeFaces edge_faces(body);
  // Whether each face (not thin) is narrow, measured once.
  std::map<int, bool> narrow_faces;
  const auto is_narrow = [&](int g) {
    const auto known = narrow_faces.find(g);
    if (known != narrow_faces.end()) {
      return known->second;
    }
    const bool answer = narrow(body.face(g), thickness);
    narrow_faces.emplace(g, answer);
    return answer;
  };
  std::set<int> grouped;
  for (const int start : thin) {
    if (grouped.count(start) > 0) {
      continue;
    }
    std::vector<int> part{start};
    std::set<int> in{start};
    for (std::size_t i = 0; i < part.size(); ++i) {
      const int f = part[i];
      for (TopExp_Explorer e(body.face(f), TopAbs_EDGE); e.More(); e.Next()) {
        const int edge = body.edge_index(e.Current());
        if (edge < 0) {
          continue;
        }
        for (const int g : edge_faces.at(edge)) {
          if (g == f || in.count(g) > 0) {
            continue;
          }
          if (thin.count(g) == 0) {
            const Crease kind = crease(TopoDS::Edge(e.Current()), body.face(f), body.face(g));
            const bool away = kind == Crease::Convex ||
                              (kind == Crease::Smooth &&
                               tighter_than(body.face(g), std::numeric_limits<double>::infinity()));
            if (!away || !is_narrow(g)) {
              continue;
            }
          }
          in.insert(g);
          part.push_back(g);
        }
      }
    }
    grouped.insert(in.begin(), in.end());
    // The faces taken in (not thin) that meet another face of the part along
    // a concave edge.
    std::vector<int> kept_part;
    for (const int f : part) {
      bool beside = false;
      if (thin.count(f) == 0) {
        for (TopExp_Explorer e(body.face(f), TopAbs_EDGE); e.More() && !beside; e.Next()) {
          const int edge = body.edge_index(e.Current());
          if (edge < 0) {
            continue;
          }
          for (const int g : edge_faces.at(edge)) {
            if (g != f && in.count(g) > 0 &&
                crease(TopoDS::Edge(e.Current()), body.face(f), body.face(g)) == Crease::Concave) {
              beside = true;
              break;
            }
          }
        }
      }
      if (!beside) {
        kept_part.push_back(f);
      }
    }
    bool open = false;
    for (const int f : kept_part) {
      open = open || removed.count(f) > 0;
    }
    if (!open && kept_part.size() + removed.size() < static_cast<std::size_t>(body.face_count())) {
      parts.push_back(kept_part);
    }
  }
  return parts;
}

// Whether two faces of the body share an edge.
bool share_an_edge(const Shape& body, const EdgeFaces& edge_faces, int f, int g) {
  for (TopExp_Explorer e(body.face(f), TopAbs_EDGE); e.More(); e.Next()) {
    const int edge = body.edge_index(e.Current());
    if (edge < 0) {
      continue;
    }
    for (const int h : edge_faces.at(edge)) {
      if (h == g) {
        return true;
      }
    }
  }
  return false;
}

// The plates of the thin parts (mitcad#4579): a pair of facing planar faces
// (Thinness::pairs) one of which belongs to a part, the other belonging to it
// too or, no wider than twice the wall (`narrow`), sharing an edge with one
// of its faces, goes with the part: the other face joins it, and the pair is
// in `of_part` (its index into `parts`), not in what is returned. A boss
// under a face, narrower than twice the wall, whose side runs a hundredth
// of a micrometre past the rim of the face it stands on has its top beyond
// the rim as a sliver facing its bottom; a hole patterned into the face over
// such a boss has its floor there. Before, the plate between them was cut
// off first, which left the boss a sliver of a side the part did not hold,
// and the boss could not be taken away. The pairs of no part are returned.
std::vector<std::pair<int, int>> plates_of_parts(const Shape& body, const std::vector<std::pair<int, int>>& pairs,
                                                 std::vector<std::vector<int>>& parts, double thickness,
                                                 std::vector<std::pair<std::pair<int, int>, std::size_t>>& of_part) {
  std::vector<std::pair<int, int>> left;
  if (parts.empty()) {
    return pairs;
  }
  const EdgeFaces edge_faces(body);
  const auto part_of = [&](int f) -> std::optional<std::size_t> {
    for (std::size_t i = 0; i < parts.size(); ++i) {
      if (std::find(parts[i].begin(), parts[i].end(), f) != parts[i].end()) {
        return i;
      }
    }
    return std::nullopt;
  };
  for (const std::pair<int, int>& pair : pairs) {
    const std::optional<std::size_t> a = part_of(pair.first);
    const std::optional<std::size_t> b = part_of(pair.second);
    if (a && b) {
      if (*a == *b) {
        of_part.emplace_back(pair, *a);
        continue;
      }
      left.push_back(pair);
      continue;
    }
    if (!a && !b) {
      left.push_back(pair);
      continue;
    }
    const std::size_t index = a ? *a : *b;
    const int other = a ? pair.second : pair.first;
    const std::vector<int>& part = parts[index];
    const bool borders = std::any_of(part.begin(), part.end(),
                                     [&](int f) { return share_an_edge(body, edge_faces, f, other); });
    if (!borders || !narrow(body.face(other), thickness)) {
      left.push_back(pair);
      continue;
    }
    parts[index].push_back(other);
    of_part.emplace_back(pair, index);
  }
  return left;
}

// The part of the body standing at a vertex where the moved surfaces of the
// faces meeting there have no common point (mitcad#4467): grown from the
// face `seed` across the edges where it turns away from its neighbour
// (convex edges, and smooth ones into convex roundings), not across the
// concave edges where the part stands on the rest of the body, so that it
// is bounded by the edges of its foot (a boss whose foot runs past the side
// of the face it stands on: its underside beyond that side, its side and
// its top). Empty where it reaches a removed face or would take every kept
// face (no part stands there, the faces at the vertex are the body's own),
// and where it meets the rest of the body along no concave edge (convex
// roundings tighter than the wall, which the cavity takes away later as
// roundings).
std::vector<int> standing_part(const Shape& body, int seed, const std::set<int>& removed,
                               const EdgeFaces& edge_faces) {
  std::vector<int> part{seed};
  std::set<int> in{seed};
  // Whether the part meets the rest of the body along a concave edge.
  bool stands = false;
  for (std::size_t i = 0; i < part.size(); ++i) {
    throw_if_cancelled();
    const int f = part[i];
    for (TopExp_Explorer e(body.face(f), TopAbs_EDGE); e.More(); e.Next()) {
      const int edge = body.edge_index(e.Current());
      if (edge < 0) {
        continue;
      }
      for (const int g : edge_faces.at(edge)) {
        if (g == f || in.count(g) > 0) {
          continue;
        }
        const Crease kind = crease(TopoDS::Edge(e.Current()), body.face(f), body.face(g));
        const bool away =
            kind == Crease::Convex ||
            (kind == Crease::Smooth && tighter_than(body.face(g), std::numeric_limits<double>::infinity()));
        if (!away) {
          stands = stands || kind == Crease::Concave;
          continue;
        }
        if (removed.count(g) > 0) {
          shell_trace("cavity: the part grown from " + primary_name(body, seed) + " reaches " +
                      primary_name(body, g) + ", a removed one, beside " + primary_name(body, f));
          return {};
        }
        in.insert(g);
        part.push_back(g);
      }
    }
  }
  if (!stands) {
    shell_trace("cavity: the part grown from " + primary_name(body, seed) + " (" + std::to_string(part.size()) +
                " faces) meets the rest of the body along no concave edge");
    return {};
  }
  if (part.size() + removed.size() >= static_cast<std::size_t>(body.face_count())) {
    shell_trace("cavity: the part grown from " + primary_name(body, seed) + " takes every kept face");
    return {};
  }
  return part;
}

// The planar face swept into the material by `depth`.
TopoDS_Shape swept_in(const TopoDS_Face& face, double depth) {
  const gp_Pln plane = *face_plane(face);
  BRepPrimAPI_MakePrism prism(face, gp_Vec(plane.Axis().Direction()) * -depth, true);
  return prism.Shape();
}

// The plates between the pairs of faces: where the faces, swept into the
// material as far as the other one, overlap.
std::vector<TopoDS_Shape> plates(const Shape& body, const std::vector<std::pair<int, int>>& pairs,
                                 double thickness) {
  std::vector<TopoDS_Shape> out;
  for (const auto& [f, g] : pairs) {
    const gp_Pln a = *face_plane(body.face(f));
    const gp_Pln b = *face_plane(body.face(g));
    const double gap =
        std::abs(gp_Vec(a.Location(), b.Location()).Dot(gp_Vec(a.Axis().Direction())));
    const double depth = gap + 0.01 * thickness;
    BRepAlgoAPI_Common common(swept_in(body.face(f), depth), swept_in(body.face(g), depth));
    if (!common.IsDone() || common.HasErrors()) {
      throw Standard_Failure("the plates could not be found");
    }
    for (TopExp_Explorer it(common.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
      out.push_back(it.Current());
    }
  }
  return out;
}

// The shapes the shape became through the steps (itself where a step left
// it alone).
std::vector<TopoDS_Shape> follow(const std::vector<History>& steps, const TopoDS_Shape& shape) {
  std::vector<TopoDS_Shape> current{shape};
  for (const History& step : steps) {
    if (step.IsNull()) {
      continue;
    }
    std::vector<TopoDS_Shape> next;
    for (const TopoDS_Shape& s : current) {
      if (step->IsRemoved(s)) {
        continue;
      }
      const NCollection_List<TopoDS_Shape>& modified = step->Modified(s);
      if (modified.IsEmpty()) {
        next.push_back(s);
      } else {
        next.insert(next.end(), modified.begin(), modified.end());
      }
    }
    current = std::move(next);
  }
  return current;
}

ShapeMap faces_of(const TopoDS_Shape& shape) {
  ShapeMap faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  return faces;
}

// The faces of `shape` the body's face became through the steps.
std::vector<TopoDS_Shape> face_images(const std::vector<History>& steps, const TopoDS_Shape& face,
                                      const ShapeMap& faces) {
  std::vector<TopoDS_Shape> images;
  for (const TopoDS_Shape& image : follow(steps, face)) {
    if (image.ShapeType() == TopAbs_FACE && faces.Contains(image)) {
      images.push_back(image);
    }
  }
  return images;
}

// A copy of `of` with the steps' history from it (mitcad#6807).
struct BodyCopy {
  TopoDS_Shape of;
  TopoDS_Shape shape;
  History history;
};

BodyCopy body_copy(const TopoDS_Shape& body) {
  const InputCopy copy(body);
  BodyCopy out{body, copy.shape(), new BRepTools_History()};
  for (const TopAbs_ShapeEnum type : {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX}) {
    ShapeMap parts;
    TopExp::MapShapes(body, type, parts);
    for (int i = 1; i <= parts.Extent(); ++i) {
      out.history->AddModified(parts(i), copy.of(parts(i)));
    }
  }
  return out;
}

// Whether a face curves away from its outside more tightly than `radius`
// somewhere: a convex rounding whose offset inside vanishes.
bool tighter_than(const TopoDS_Face& face, double radius) {
  const BRepAdaptor_Surface adaptor(face, false);
  if (adaptor.GetType() == GeomAbs_Plane) {
    return false;
  }
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return false;
  }
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const double outward = face.Orientation() == TopAbs_REVERSED ? -1.0 : 1.0;
  GeomLProp_SLProps props(surface, 2, 1.0e-9);
  for (int i = 0; i <= 4; ++i) {
    for (int j = 0; j <= 4; ++j) {
      props.SetParameters(u1 + (u2 - u1) * i / 4, v1 + (v2 - v1) * j / 4);
      if (!props.IsCurvatureDefined()) {
        continue;
      }
      // A positive curvature bends towards the surface's normal.
      for (const double k : {props.MaxCurvature(), props.MinCurvature()}) {
        if (k * outward < 0 && 1.0 / std::abs(k) <= radius + kTolerance) {
          return true;
        }
      }
    }
  }
  return false;
}

// Whether a face curves away from its outside at least as tightly as
// `radius` everywhere (to a hundredth of it: a rounding is a spline that
// follows its circle to a ten-thousandth of a mm or so, which its curvature
// shows several times over): a rounding whose offset inside by `radius`
// vanishes whole, so that the inside of a wall that thick is the same with
// it and without it.
bool tight_everywhere(const TopoDS_Face& face, double radius) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return false;
  }
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const double outward = face.Orientation() == TopAbs_REVERSED ? -1.0 : 1.0;
  GeomLProp_SLProps props(surface, 2, 1.0e-9);
  bool any = false;
  for (int i = 0; i <= 4; ++i) {
    for (int j = 0; j <= 4; ++j) {
      props.SetParameters(u1 + (u2 - u1) * i / 4, v1 + (v2 - v1) * j / 4);
      if (!props.IsCurvatureDefined()) {
        continue;
      }
      any = true;
      // The tightest bend away from the outside (tighter_than's sign).
      const double bend = std::max(-props.MaxCurvature() * outward, -props.MinCurvature() * outward);
      if (!(bend * radius * 1.01 >= 1.0)) {
        return false;
      }
    }
  }
  return any;
}

// The memory in effect in this thread (CavityMemory), null without one.
thread_local CavityKept* kept_now = nullptr;

// The same shapes, in the same order.
bool same_shapes(const std::vector<TopoDS_Shape>& a, const std::vector<TopoDS_Shape>& b) {
  return std::equal(a.begin(), a.end(), b.begin(), b.end(),
                    [](const TopoDS_Shape& x, const TopoDS_Shape& y) { return x.IsSame(y); });
}

} // namespace

// (mitcad#6070) What a CavityMemory holds. Every entry holds the shapes it is
// about, so that no other shape comes to have their address while it lives.
struct CavityKept {
  // The faces taken away from a body (without_faces): the body without them,
  // null where they could not be.
  struct Removal {
    int cavity = 0;
    TopoDS_Shape body;
    std::vector<TopoDS_Shape> faces;
    TopoDS_Shape plain;
    History history;
  };
  // How much a body changed (volume_change).
  struct Change {
    int cavity = 0;
    TopoDS_Shape before;
    TopoDS_Shape after;
    double allowed = 0.0;
    double change = 0.0;
  };
  // The cavity being built; an answer is given to later ones than its own.
  int cavity = 0;
  std::vector<Removal> removals;
  std::vector<Change> changes;
  // The bodies' volumes by the adaptive integration (precise_volume).
  std::vector<std::pair<TopoDS_Shape, double>> volumes;
  int known_removals = 0;
  bool crashed = false;
};

CavityMemory::CavityMemory() : m_kept(std::make_unique<CavityKept>()), m_outer(kept_now) { kept_now = m_kept.get(); }

CavityMemory::~CavityMemory() { kept_now = m_outer; }

void CavityMemory::next_cavity() { ++m_kept->cavity; }

int CavityMemory::removals() const { return static_cast<int>(m_kept->removals.size()); }

int CavityMemory::known_removals() const { return m_kept->known_removals; }

bool CavityMemory::crashed() const { return m_kept->crashed; }

namespace {

// The body without the faces, its neighbours extended to close the gap;
// null when they cannot be taken away.
TopoDS_Shape faces_taken_away(const TopoDS_Shape& body, const std::vector<TopoDS_Shape>& faces, History& history) {
  BRepAlgoAPI_Defeaturing defeature;
  defeature.SetShape(body);
  for (const TopoDS_Shape& face : faces) {
    defeature.AddFaceToRemove(face);
  }
  // (mitcad#6070) A body with only some of them taken away is never used, so
  // the removal ends at the first group of faces that stays (port patch 6070).
  // One of the slivers of a reported body cannot go: the kernel went on with
  // the other groups and merged the faces of what came of it, for nothing.
  defeature.SetStopAtFirstFailure(true);
  defeature.SetRunParallel(false);
  defeature.SetToFillHistory(true);
  build(defeature);
  if (!defeature.IsDone() || defeature.HasErrors() ||
      defeature.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature)) ||
      !is_valid(defeature.Shape())) {
    // (Why, for the trace: mitcad#4466.)
    shell_trace(std::string("cavity: the faces could not be taken away: ") +
                (!defeature.IsDone() || defeature.HasErrors() ? "the geometry kernel failed"
                 : defeature.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature))
                     ? "no face beside them extends over their roots"
                     : "the body without them is not valid"));
    return TopoDS_Shape();
  }
  history = defeature.History();
  return defeature.Shape();
}

// faces_taken_away, or what an earlier cavity of the shell had for the same
// faces of the same body (CavityMemory, mitcad#6070).
TopoDS_Shape without_faces(const TopoDS_Shape& body, const std::vector<TopoDS_Shape>& faces, History& history) {
  if (kept_now != nullptr) {
    for (const CavityKept::Removal& known : kept_now->removals) {
      if (known.cavity < kept_now->cavity && known.body.IsEqual(body) && same_shapes(known.faces, faces)) {
        ++kept_now->known_removals;
        shell_trace(known.plain.IsNull() ? "cavity: these faces could not be taken away from this body before"
                                         : "cavity: the body without these faces is known from before");
        if (!known.plain.IsNull()) {
          history = known.history;
        }
        return known.plain;
      }
    }
  }
  History made;
  const TopoDS_Shape plain = faces_taken_away(body, faces, made);
  if (!plain.IsNull()) {
    history = made;
  }
  if (kept_now != nullptr) {
    kept_now->removals.push_back(CavityKept::Removal{kept_now->cavity, body, faces, plain, made});
  }
  return plain;
}

// Adds to the faces the curved faces beside them (not in `keep`), which may
// have to go with them (a chamfer round a rounded corner). False when there
// are none.
bool grow(const TopoDS_Shape& body, std::vector<TopoDS_Shape>& faces, const ShapeMap& keep) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edge_faces;
  TopExp::MapShapesAndAncestors(body, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  ShapeMap chosen;
  for (const TopoDS_Shape& face : faces) {
    chosen.Add(face);
  }
  const std::size_t before = faces.size();
  for (std::size_t i = 0; i < before; ++i) {
    for (TopExp_Explorer e(faces[i], TopAbs_EDGE); e.More(); e.Next()) {
      for (const TopoDS_Shape& next : edge_faces.FindFromKey(e.Current())) {
        if (!chosen.Contains(next) && !keep.Contains(next) &&
            BRepAdaptor_Surface(TopoDS::Face(next), false).GetType() != GeomAbs_Plane) {
          chosen.Add(next);
          faces.push_back(next);
        }
      }
    }
  }
  return faces.size() > before;
}

// A solid of the closed shells of an offset.
TopoDS_Shape as_solid(const TopoDS_Shape& shape) {
  if (TopExp_Explorer(shape, TopAbs_SOLID).More()) {
    return shape;
  }
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  bool any = false;
  for (TopExp_Explorer it(shape, TopAbs_SHELL); it.More(); it.Next()) {
    builder.Add(solid, it.Current());
    any = true;
  }
  if (!any) {
    return TopoDS_Shape();
  }
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

double solid_volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The volume by the geometry kernel's adaptive integration (relative
// precision 1e-7 asked). The fixed-order integration of solid_volume() is
// off by several mm3, and by a different amount after each boolean, on a
// body whose faces are bounded by a spline (mitcad#4370: a plate 1 mm thick
// with a spline outline 1000 across, 160 921 mm3, came out 3.5 mm3 larger
// after a cylinder that cut nothing of it, and 51 mm3 smaller with six
// holes of 0.05 mm3 each filled). Its holes were then taken for cuts that
// do not fill exactly. The adaptive volume of such a body can be far off
// too (a plate of 159 748 mm3 with a periodic spline side came out
// 150 823), but by the same amount before and after a cut that leaves the
// spline side as it is: the holes of that plate fill exactly with it. A cut
// that rebuilds a face the spline bounds changes it (mitcad#4394), so the
// fill check measures only the pieces where the shapes differ.
double precise_volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1.0e-7, true);
  return props.Mass();
}

double face_area(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// The face's surface as a face reaching past the box on every side, as far
// as the surface goes.
TopoDS_Face surface_beyond(const TopoDS_Face& face, const Bnd_Box& box) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull() || box.IsVoid()) {
    return TopoDS_Face();
  }
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  double su1 = 0, su2 = 0, sv1 = 0, sv2 = 0;
  surface->Bounds(su1, su2, sv1, sv2);
  const double reach = std::sqrt(box.SquareExtent()) + 1.0;
  if (surface->IsUPeriodic()) {
    u1 = su1;
    u2 = su1 + surface->UPeriod();
  } else {
    u1 = std::max(su1, u1 - reach);
    u2 = std::min(su2, u2 + reach);
  }
  if (surface->IsVPeriodic()) {
    v1 = sv1;
    v2 = sv1 + surface->VPeriod();
  } else {
    v1 = std::max(sv1, v1 - reach);
    v2 = std::min(sv2, v2 + reach);
  }
  BRepBuilderAPI_MakeFace make(surface, u1, u2, v1, v2, Precision::Confusion());
  return make.IsDone() ? make.Face() : TopoDS_Face();
}

// Whether the edge lies on the shape (at its ends and its middle).
bool lies_on(const TopoDS_Edge& edge, DistanceTo& shape) {
  const BRepAdaptor_Curve curve(edge);
  const double reach = std::max(10 * kTolerance, BRep_Tool::Tolerance(edge));
  for (const double s : {0.0, 0.5, 1.0}) {
    const gp_Pnt point = curve.Value(curve.FirstParameter() + s * (curve.LastParameter() - curve.FirstParameter()));
    const BRepExtrema_DistShapeShape& distance = shape.measure(point);
    if (!distance.IsDone() || distance.Value() > reach) {
      return false;
    }
  }
  return true;
}

bool lies_on(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  DistanceTo to_face(face);
  return lies_on(edge, to_face);
}

bool lies_on(const TopoDS_Vertex& vertex, DistanceTo& shape) {
  const BRepExtrema_DistShapeShape& distance = shape.measure(vertex);
  return distance.IsDone() && distance.Value() <= std::max(10 * kTolerance, BRep_Tool::Tolerance(vertex));
}

// The solids' classifiers, each loaded once.
using Classifiers = std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>>;

Classifiers classifiers_of(const std::vector<TopoDS_Shape>& solids) {
  Classifiers out;
  for (const TopoDS_Shape& solid : solids) {
    out.push_back(std::make_unique<BRepClass3d_SolidClassifier>(solid));
  }
  return out;
}

// Whether the point is inside (or on) one of the solids.
bool in_any(const Classifiers& solids, const gp_Pnt& point, TopAbs_State state) {
  for (const std::unique_ptr<BRepClass3d_SolidClassifier>& classifier : solids) {
    classifier->Perform(point, 1.0e-6);
    if (classifier->State() == state) {
      return true;
    }
  }
  return false;
}

// Thin parts split off at their roots (mitcad#1240), for those no face
// round can be extended over the root (a fin whose ends continue the body's
// sides): the faces a thin face stands on concavely give the surfaces the
// shape is split by, together with those of the other thin faces that share
// one of them (a fin in a corner stands on two, a curved root is split by
// its whole surface, mitcad#1241); the pieces the thin faces bound are the parts, unless they are
// thicker than the thin parts can be (more volume than the wall times
// their area), are all of the shape, or hold all of a removed face. The
// faces the shape was split by go into `seams`.
std::vector<TopoDS_Shape> parts_at_roots(const TopoDS_Shape& shape, const std::vector<TopoDS_Shape>& thin,
                                         const ShapeMap& removed, double thickness, TopoDS_Compound& seams) {
  std::vector<TopoDS_Shape> parts;
  BRep_Builder builder;
  builder.MakeCompound(seams);
  if (thin.empty()) {
    return parts;
  }
  // The thin faces as the shape holds them (their normals out of it).
  const ShapeMap all = faces_of(shape);
  ShapeMap thin_faces;
  for (const TopoDS_Shape& face : thin) {
    if (all.Contains(face)) {
      thin_faces.Add(all.FindKey(all.FindIndex(face)));
    }
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edge_faces;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  // Each thin face's root: its edges where it stands concavely on another
  // face, and that face.
  std::vector<std::vector<std::pair<TopoDS_Edge, TopoDS_Face>>> roots;
  for (int i = 1; i <= thin_faces.Extent(); ++i) {
    const TopoDS_Face& face = TopoDS::Face(thin_faces(i));
    std::vector<std::pair<TopoDS_Edge, TopoDS_Face>> root;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      if (!edge_faces.Contains(e.Current())) {
        continue;
      }
      for (const TopoDS_Shape& other : edge_faces.FindFromKey(e.Current())) {
        if (thin_faces.Contains(other)) {
          continue;
        }
        const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
        if (crease(edge, face, TopoDS::Face(other)) == Crease::Concave) {
          root.emplace_back(edge, TopoDS::Face(other));
        }
      }
    }
    roots.push_back(root);
  }
  Bnd_Box box;
  BRepBndLib::Add(shape, box);
  std::vector<bool> done(roots.size(), false);
  for (std::size_t i = 0; i < roots.size(); ++i) {
    if (done[i] || roots[i].empty()) {
      continue;
    }
    done[i] = true;
    // The surfaces the root lies on (a fin in a corner stands on two,
    // mitcad#1241), each once, reaching past the body: false when one
    // cannot be made.
    std::vector<TopoDS_Face> surfaces;
    const auto add_surfaces = [&](std::size_t j) {
      for (const std::pair<TopoDS_Edge, TopoDS_Face>& root : roots[j]) {
        if (std::any_of(surfaces.begin(), surfaces.end(),
                        [&](const TopoDS_Face& surface) { return lies_on(root.first, surface); })) {
          continue;
        }
        const TopoDS_Face surface = surface_beyond(root.second, box);
        if (surface.IsNull()) {
          return false;
        }
        surfaces.push_back(surface);
      }
      return true;
    };
    if (!add_surfaces(i)) {
      continue;
    }
    // With it the thin faces whose roots share a surface with it, and
    // theirs, until none is left.
    std::vector<std::size_t> group{i};
    bool grown = true;
    bool whole = true;
    while (grown && whole) {
      grown = false;
      for (std::size_t j = i + 1; j < roots.size() && whole; ++j) {
        if (done[j] || roots[j].empty()) {
          continue;
        }
        const bool shares = std::any_of(roots[j].begin(), roots[j].end(), [&](const std::pair<TopoDS_Edge, TopoDS_Face>& root) {
          return std::any_of(surfaces.begin(), surfaces.end(),
                             [&](const TopoDS_Face& surface) { return lies_on(root.first, surface); });
        });
        if (shares) {
          group.push_back(j);
          done[j] = true;
          grown = true;
          whole = add_surfaces(j);
        }
      }
    }
    if (!whole) {
      continue;
    }
    BRepAlgoAPI_Splitter splitter;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(shape);
    NCollection_List<TopoDS_Shape> tools;
    for (const TopoDS_Face& surface : surfaces) {
      tools.Append(surface);
    }
    splitter.SetArguments(arguments);
    splitter.SetTools(tools);
    splitter.SetNonDestructive(true);
    build(splitter);
    if (!splitter.IsDone() || splitter.HasErrors()) {
      continue;
    }
    // Points just inside the thin faces.
    std::vector<gp_Pnt> points;
    for (const std::size_t j : group) {
      for (const Sample& sample : samples(TopoDS::Face(thin_faces(static_cast<int>(j) + 1)))) {
        points.push_back(sample.point.Translated(gp_Vec(sample.normal) * -0.5 * kRayStart));
      }
    }
    std::vector<TopoDS_Shape> held;
    std::vector<TopoDS_Shape> rest;
    for (TopExp_Explorer it(splitter.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
      const Classifiers piece = classifiers_of({it.Current()});
      const bool holds = std::any_of(points.begin(), points.end(),
                                     [&](const gp_Pnt& point) { return in_any(piece, point, TopAbs_IN); });
      (holds ? held : rest).push_back(it.Current());
    }
    bool fits = !held.empty() && !rest.empty();
    for (const TopoDS_Shape& piece : held) {
      fits = fits && solid_volume(piece) <= thickness * face_area(piece);
    }
    const Classifiers held_solids = fits ? classifiers_of(held) : Classifiers();
    const Classifiers rest_solids = fits ? classifiers_of(rest) : Classifiers();
    for (int r = 1; fits && r <= removed.Extent(); ++r) {
      bool in_held = false;
      bool in_rest = false;
      for (const Sample& sample : samples(TopoDS::Face(removed(r)))) {
        in_held = in_held || in_any(held_solids, sample.point, TopAbs_ON);
        in_rest = in_rest || in_any(rest_solids, sample.point, TopAbs_ON);
      }
      fits = in_rest || !in_held;
    }
    if (fits) {
      parts.insert(parts.end(), held.begin(), held.end());
      for (const TopoDS_Face& surface : surfaces) {
        builder.Add(seams, surface);
      }
    }
  }
  return parts;
}

// The cavity inside an offset whose faces cross each other (mitcad#2968):
// the offset's faces split where they cross and made into volumes; the
// volumes on the inside of every face round them (each face turned as the
// offset turns it, out of the cavity) are the cavity, the others are where
// the walls of two faces overlap (those of neighbouring bores nearer to
// each other than twice the wall: the kernel's offset gives each bore its
// own tube of wall, and the tubes cross) and so belong to the wall. The
// offset itself where its faces make one volume (they do not cross) or
// cannot be made into volumes; null where no volume is on the inside of
// its faces. `history` (the offset's) is carried through the split.
//
// The volumes the offset's faces make (`maker`, run here) and those on the
// inside of every face round them (`inside`, `kept` of them). False where
// the faces cannot be made into volumes.
struct OffsetVolumes {
  int volumes = 0;
  int kept = 0;
  TopoDS_Compound inside;
};

// Runs job(k) for each k below `count` on the geometry kernel's threads
// (parallel_jobs), under this thread's cancel request. An error a job raises
// is thrown here as it was raised, the first in the order of k, so that the
// cavity's steps take it as one of their own (parallel_jobs alone would make
// a kernel failure an error of the whole operation). A job writes only what
// is its own, and no trace.
void beside_each_other(std::size_t count, const std::function<void(std::size_t)>& job) {
  std::vector<std::exception_ptr> errors(count);
  parallel_jobs(count, [&](std::size_t k) {
    try {
      OCC_CATCH_SIGNALS
      auto work = [&] { job(k); };
      recoverable(work);
    } catch (...) {
      errors[k] = std::current_exception();
    }
  });
  for (const std::exception_ptr& error : errors) {
    if (error) {
      std::rethrow_exception(error);
    }
  }
}

// The volumes `faces` make, each face turned out of the cavity; none is
// looked at where they make fewer than `least`. With `parallel` the kernel
// intersects the pairs of faces beside each other.
bool volumes_of_faces(const NCollection_List<TopoDS_Shape>& faces, std::size_t least, bool parallel,
                      BOPAlgo_MakerVolume& maker, OffsetVolumes& split) {
  maker.SetArguments(faces);
  maker.SetRunParallel(parallel);
  maker.SetIntersect(true);
  maker.SetNonDestructive(true);
  interruptible([&](const Message_ProgressRange& range) { maker.Perform(range); });
  if (maker.HasErrors() || maker.Shape().IsNull()) {
    shell_trace("cavity: the offset's faces could not be made into volumes");
    return false;
  }
  std::vector<TopoDS_Shape> volumes;
  for (TopExp_Explorer s(maker.Shape(), TopAbs_SOLID); s.More(); s.Next()) {
    volumes.push_back(s.Current());
  }
  split.volumes = static_cast<int>(volumes.size());
  BRep_Builder builder;
  builder.MakeCompound(split.inside);
  if (volumes.size() < least) {
    return true;
  }
  // The offset's face (as the offset turns it) each piece comes from.
  NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher> origin;
  for (const TopoDS_Shape& face : faces) {
    const NCollection_List<TopoDS_Shape>& splits = maker.Modified(face);
    if (splits.IsEmpty()) {
      if (!origin.IsBound(face)) {
        origin.Bind(face, face);
      }
      continue;
    }
    for (const TopoDS_Shape& piece_face : splits) {
      if (!origin.IsBound(piece_face)) {
        origin.Bind(piece_face, face);
      }
    }
  }
  const occ::handle<IntTools_Context> context = new IntTools_Context();
  for (const TopoDS_Shape& volume : volumes) {
    bool within = true;
    bool any = false;
    // A volume's faces turn out of it.
    for (TopExp_Explorer f(volume, TopAbs_FACE); f.More() && within; f.Next()) {
      const TopoDS_Shape* from = origin.Seek(f.Current());
      if (from == nullptr) {
        continue;
      }
      any = true;
      within = !BOPTools_AlgoTools::IsSplitToReverse(TopoDS::Face(f.Current()), TopoDS::Face(*from), context);
    }
    if (within && any) {
      builder.Add(split.inside, volume);
      ++split.kept;
    }
  }
  return true;
}

bool split_into_volumes(const TopoDS_Shape& piece, BOPAlgo_MakerVolume& maker, OffsetVolumes& split) {
  // The offset as a closed solid turned out of its material: the kernel's
  // offset may come with its faces turned into the cavity (an offset of a
  // body with roundings vanishing in it did), which would have put every
  // volume outside its faces, or the wrong one inside (mitcad#2968).
  BRep_Builder solid_builder;
  TopoDS_Solid oriented;
  solid_builder.MakeSolid(oriented);
  bool any_shell = false;
  for (TopExp_Explorer s(piece, TopAbs_SHELL); s.More(); s.Next()) {
    solid_builder.Add(oriented, s.Current());
    any_shell = true;
  }
  if (!any_shell) {
    return false;
  }
  BRepLib::OrientClosedSolid(oriented);
  NCollection_List<TopoDS_Shape> faces;
  for (TopExp_Explorer f(oriented, TopAbs_FACE); f.More(); f.Next()) {
    faces.Append(f.Current());
  }
  // (mitcad#7190) Said before it runs: every face is met with every other
  // whose box touches its own, which can take minutes with hundreds of them.
  shell_trace("cavity: the offset's " + std::to_string(faces.Extent()) + " faces are split where they cross");
  return volumes_of_faces(faces, 2, false, maker, split);
}

// (The cavity inside an offset whose faces cross: see above.)
TopoDS_Shape without_crossings(const TopoDS_Shape& piece, const History& history) {
  BOPAlgo_MakerVolume maker;
  OffsetVolumes split;
  if (!split_into_volumes(piece, maker, split) || split.volumes <= 1) {
    return piece;
  }
  shell_trace("cavity: the offset's faces cross; " + std::to_string(split.kept) + " of " +
              std::to_string(split.volumes) + " volumes they make are inside them");
  if (split.kept == 0) {
    return TopoDS_Shape();
  }
  history->Merge(maker.History());
  return split.inside;
}

// How much further than the others faces go in.
using Depths = NCollection_DataMap<TopoDS_Shape, double, TopTools_ShapeMapHasher>;

// Whether every face of the shape lies on a plane.
bool all_planar(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current()), false).GetType() != GeomAbs_Plane) {
      return false;
    }
  }
  return true;
}

// Runs the geometry kernel's offset of the cavity (`offset`, given the range
// a cancel stops) so that a failure it raises, or a crash inside it (a fault
// OCCT's handlers turn into an exception: OSD_Signal, on Windows
// OSD_Exception), is that offset failing (false), as a refusal is: the
// cavity then goes on with its next step, taking the roundings tighter than
// the wall away first (mitcad#2968: acid-9's twisted tower, whose 1 mm
// roundings a 1 mm wall offsets by exactly their radius, crashed inside the
// offset, and the crash ended the whole cavity). A cancel or a failed
// allocation goes on as it is.
//
// With MITCAD_SHELL_TRACE (mitcad#6054): the time of each stretch of the
// cavity, "shell trace: step cavity: <what>: <seconds> s", from the mark
// before it (the first from when the laps began). The whole cavity's time
// alone did not say which of its offsets and measurements took it. Nothing
// is timed or written without the trace.
class CavityLaps {
public:
  CavityLaps() : m_on(shell_tracing()), m_from(std::chrono::steady_clock::now()) {}
  void mark(const char* what) {
    if (!m_on) {
      return;
    }
    const auto now = std::chrono::steady_clock::now();
    char seconds[32];
    std::snprintf(seconds, sizeof seconds, "%.3f s", std::chrono::duration<double>(now - m_from).count());
    shell_trace(std::string("step cavity: ") + what + ": " + seconds);
    m_from = now;
  }

private:
  bool m_on;
  std::chrono::steady_clock::time_point m_from;
};

// How many offsets the cavity being built in this thread has run: with
// MITCAD_TEST_OCCT_CRASH="shell and cavity offsets" the first crashes as a
// segmentation fault inside it would, for the tests.
thread_local int cavity_offsets_run = 0;

// What stopped the cavity of the shell being built in this thread
// (cavity_stop, mitcad#4550).
thread_local CavityStop cavity_stop_now;

// (mitcad#6070) With MITCAD_SHELL_TRACE each of these offsets says where the
// kernel spent its time, as the kernel's wall of the body does (StepWatch):
// "shell trace: the cavity's offset: ..." lines, the last one with the steps
// that took longest. The time of the whole offset alone (CavityLaps) did not
// say which of the kernel's steps a cavity of ten seconds waits for.
template <class Offset>
bool kernel_offset_ran(Offset&& offset) {
  std::optional<StepWatch> steps;
  if (shell_tracing()) {
    steps.emplace([](const std::string& line) { shell_trace("the cavity's offset: " + line); });
  }
  try {
    OCC_CATCH_SIGNALS
    auto work = [&] {
      if (cavity_offsets_run++ == 0) {
        crash_if_asked("shell and cavity offsets");
      }
      interruptible(offset, nullptr, steps ? &*steps : nullptr);
    };
    recoverable(work);
    if (steps) {
      steps->finish("returned");
    }
    return true;
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const OSD_Signal& crash) {
    shell_trace(std::string("cavity: the inward offset crashed: ") + crash.what());
    cavity_stop_now.offset = "crashes";
    if (kept_now != nullptr) {
      kept_now->crashed = true;
    }
  } catch (const OSD_Exception& crash) {
    shell_trace(std::string("cavity: the inward offset crashed: ") + crash.what());
    cavity_stop_now.offset = "crashes";
    if (kept_now != nullptr) {
      kept_now->crashed = true;
    }
  } catch (const Standard_Failure& failure) {
    shell_trace(std::string("cavity: the inward offset raised ") + typeid(failure).name() + ": " + failure.what());
    cavity_stop_now.offset = "fails";
  }
  return false;
}

// The cavity: each solid of the shape offset inside by the wall, the faces
// in `out` moved out by `push`, those in `deeper` in by `deep` and those in
// `extra` that much further. Null when an offset fails (or crashes,
// kernel_offset_ran); `steps` gets each
// solid's history. With `complete`, every offset face is intersected with
// every other (the geometry kernel's complete intersection, made for solids
// of planar faces with sharp corners; shell_by_cavity says when).
TopoDS_Shape offset_inside(const TopoDS_Shape& shape, double thickness, GeomAbs_JoinType join,
                           const ShapeMap& out, double push, const ShapeMap& deeper, double deep,
                           const Depths& extra, bool complete, std::vector<History>& steps) {
  BRep_Builder builder;
  TopoDS_Compound cavity;
  builder.MakeCompound(cavity);
  steps.clear();
  CavityLaps laps;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    const TopoDS_Shape& solid = it.Current();
    shell_dump("cavity-offset-input", solid);
    if (shell_tracing()) {
      // (mitcad#6807: an offset widens the tolerances of the body it runs
      // on, and the same body then may have no offset any more.)
      char widest[96];
      std::snprintf(widest, sizeof widest, "cavity: offset of a body of %.3e edge and %.3e vertex tolerance",
                    BRep_Tool::MaxTolerance(solid, TopAbs_EDGE), BRep_Tool::MaxTolerance(solid, TopAbs_VERTEX));
      shell_trace(widest);
    }
    BRepOffset_MakeOffset maker;
    maker.Initialize(solid, -thickness, kTolerance, BRepOffset_Skin, complete, false, join, false, false);
    for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
      const double* more = extra.Seek(f.Current());
      if (out.Contains(f.Current())) {
        maker.SetOffsetOnFace(TopoDS::Face(f.Current()), push);
      } else if (deeper.Contains(f.Current())) {
        maker.SetOffsetOnFace(TopoDS::Face(f.Current()), -deep - (more ? *more : 0.0));
      } else if (more) {
        maker.SetOffsetOnFace(TopoDS::Face(f.Current()), -thickness - *more);
      }
    }
    const bool ran = kernel_offset_ran([&](const Message_ProgressRange& range) {
      // (For tests, mitcad#7296: every offset refused, so that a way of the
      // cavity that needs none has to build the wall.)
      if (refusal_asked("shell and cavity offsets")) {
        throw Standard_Failure("refused for a test");
      }
      maker.MakeOffsetShape(range);
    });
    laps.mark("the kernel's inward offset");
    if (!ran) {
      return TopoDS_Shape();
    }
    if (!maker.IsDone() || maker.Shape().IsNull()) {
      if (shell_tracing()) {
        // (mitcad#6807: the same error stands for several refusals; what the
        // kernel had built by then tells them apart.)
        if (maker.IsLeftUntrimmed()) {
          shell_trace("cavity: a face of the inward offset is left as large as it was enlarged to");
        }
        shell_dump("cavity-offset", maker.Shape());
      }
      shell_trace("cavity: the inward offset failed (BRepOffset_Error " + std::to_string(static_cast<int>(maker.Error())) + ")");
      cavity_stop_now.offset = "fails";
      // (mitcad#6614) Built to its end, but a face is missing and it is not
      // valid: the kernel says it is not done, and Shape() still holds it to
      // place what is broken (invalid_offset).
      const bool built = maker.Error() == BRepOffset_UnknownError && !maker.Shape().IsNull();
      const TopoDS_Shape broken = built ? as_solid(maker.Shape()) : TopoDS_Shape();
      if (!broken.IsNull() && !is_valid(broken)) {
        cavity_stop_now.offset = "is not valid";
        if (cavity_stop_now.invalid_offset.IsNull()) {
          cavity_stop_now.invalid_offset = broken;
        }
      }
      return TopoDS_Shape();
    }
    const TopoDS_Shape piece = as_solid(maker.Shape());
    const bool valid = !piece.IsNull() && is_valid(piece);
    laps.mark("the inward offset checked");
    if (piece.IsNull() || !valid || !(solid_volume(piece) > kTolerance)) {
      shell_trace(piece.IsNull() ? "cavity: the inward offset closed no solid"
                  : !valid       ? "cavity: the inward offset is not valid"
                                 : "cavity: the inward offset is empty");
      cavity_stop_now.offset = piece.IsNull() ? "closes no solid"
                               : !valid       ? "is not valid"
                                              : "is empty";
      if (!piece.IsNull() && !valid && cavity_stop_now.invalid_offset.IsNull()) {
        cavity_stop_now.invalid_offset = piece;
      }
      if (shell_tracing() && !piece.IsNull()) {
        shell_dump("cavity-offset", piece);
        try {
          require_valid(piece, "the inward offset");
        } catch (const std::runtime_error& error) {
          shell_trace(std::string("cavity: ") + error.what());
        }
      }
      return TopoDS_Shape();
    }
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(solid);
    const History history = new BRepTools_History(arguments, maker);
    laps.mark("the inward offset's volume and history taken");
    const TopoDS_Shape inside = without_crossings(piece, history);
    laps.mark("the inward offset's crossings looked for");
    if (inside.IsNull()) {
      shell_trace("cavity: the inward offset crosses itself everywhere");
      cavity_stop_now.offset = "crosses itself everywhere";
      return TopoDS_Shape();
    }
    steps.push_back(history);
    builder.Add(cavity, inside);
  }
  return cavity;
}

// The faces of the shape as a compound.
TopoDS_Compound face_compound(const TopoDS_Shape& shape) {
  BRep_Builder builder;
  TopoDS_Compound faces;
  builder.MakeCompound(faces);
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    builder.Add(faces, it.Current());
  }
  return faces;
}

// --- The cavity between the moved faces (mitcad#7296)

// The most faces of a body whose moved faces are all intersected with one
// another: the pairs grow with the square of the faces.
constexpr int kMostMovedFaces = 24;

// A volume thinner than this on average is no part of the cavity: a sliver
// between two moved surfaces that cross at a grazing angle, where they lie
// within the intersection's tolerance of each other.
constexpr double kSliver = 1.0e-3;

// Whether the solid's kept faces (those not in `out`) meet one another only
// along sharp convex edges, two at each: the cavity under them is then what
// lies on the inside of every one of them moved in by the wall.
bool kept_edges_convex(const TopoDS_Shape& solid, const ShapeMap& out) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_along;
  TopExp::MapShapesAndUniqueAncestors(solid, TopAbs_EDGE, TopAbs_FACE, faces_along);
  for (int i = 1; i <= faces_along.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces_along.FindKey(i));
    if (BRep_Tool::Degenerated(edge)) {
      return false;
    }
    const NCollection_List<TopoDS_Shape>& faces = faces_along(i);
    bool open = false;
    for (const TopoDS_Shape& face : faces) {
      open = open || out.Contains(face);
    }
    if (open) {
      continue;
    }
    if (faces.Extent() != 2 ||
        crease(edge, TopoDS::Face(faces.First()), TopoDS::Face(faces.Last())) != Crease::Convex) {
      return false;
    }
  }
  return true;
}

// The face's surface moved `by` along the face's normal out of the material,
// as a face turned as the face is that reaches about `reach` past it on
// every side: a plane past the box; a B-spline or Bezier surface extended
// with matching tangents, as the geometry kernel's own offset extends it;
// another surface along itself. Null where it cannot be made.
TopoDS_Face moved_beyond(const TopoDS_Face& face, const Bnd_Box& box, double by, double reach) {
  if (const std::optional<gp_Pln> plane = face_plane(face)) {
    // (face_plane's normal points out of the material.)
    return plane_face(plane->Translated(gp_Vec(plane->Axis().Direction()) * by), box);
  }
  const bool reversed = face.Orientation() == TopAbs_REVERSED;
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  while (const auto trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  if (surface.IsNull()) {
    return TopoDS_Face();
  }
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  double su1 = 0, su2 = 0, sv1 = 0, sv2 = 0;
  surface->Bounds(su1, su2, sv1, sv2);
  if (surface->IsKind(STANDARD_TYPE(Geom_BoundedSurface))) {
    // On a copy: the body's surface stays as it is. Of the face's own
    // parameters where the surface goes on past it.
    const double eps = 1.0e-6;
    const bool whole = u1 - su1 <= eps * (su2 - su1) && su2 - u2 <= eps * (su2 - su1) &&
                       v1 - sv1 <= eps * (sv2 - sv1) && sv2 - v2 <= eps * (sv2 - sv1);
    occ::handle<Geom_BoundedSurface> longer;
    if (whole) {
      longer = occ::down_cast<Geom_BoundedSurface>(surface->Copy());
    } else {
      longer = GeomConvert::SurfaceToBSplineSurface(new Geom_RectangularTrimmedSurface(
          surface, std::max(u1, su1), std::min(u2, su2), std::max(v1, sv1), std::min(v2, sv2)));
    }
    if (longer.IsNull() || ends_meet(longer, true) || ends_meet(longer, false)) {
      return TopoDS_Face();
    }
    for (const bool in_u : {true, false}) {
      for (const bool after : {false, true}) {
        GeomLib::ExtendSurfByLength(longer, reach, 1, in_u, after);
      }
    }
    surface = longer;
    surface->Bounds(u1, u2, v1, v2);
  } else {
    gp_Pnt point;
    gp_Vec du, dv;
    surface->D1((u1 + u2) / 2, (v1 + v2) / 2, point, du, dv);
    if (du.Magnitude() < 1.0e-9 || dv.Magnitude() < 1.0e-9) {
      return TopoDS_Face();
    }
    const double u_reach = reach / du.Magnitude();
    const double v_reach = reach / dv.Magnitude();
    u1 = surface->IsUPeriodic() ? u1 - u_reach : std::max(su1, u1 - u_reach);
    u2 = surface->IsUPeriodic() ? u2 + u_reach : std::min(su2, u2 + u_reach);
    v1 = surface->IsVPeriodic() ? v1 - v_reach : std::max(sv1, v1 - v_reach);
    v2 = surface->IsVPeriodic() ? v2 + v_reach : std::min(sv2, v2 + v_reach);
    if ((surface->IsUPeriodic() && u2 - u1 >= surface->UPeriod()) ||
        (surface->IsVPeriodic() && v2 - v1 >= surface->VPeriod())) {
      return TopoDS_Face();
    }
    if (const auto cone = occ::down_cast<Geom_ConicalSurface>(surface)) {
      const double apex = -cone->RefRadius() / std::sin(cone->SemiAngle());
      if (v1 <= apex && apex <= v2) {
        return TopoDS_Face();
      }
    }
  }
  if (by != 0.0) {
    BRepOffset_Status status = BRepOffset_Good;
    surface = BRepOffset::Surface(surface, reversed ? -by : by, status);
    if (surface.IsNull() || status != BRepOffset_Good) {
      return TopoDS_Face();
    }
  }
  const BRepBuilderAPI_MakeFace maker(surface, u1, u2, v1, v2, kTolerance);
  if (!maker.IsDone()) {
    return TopoDS_Face();
  }
  TopoDS_Face made = maker.Face();
  if (reversed) {
    made.Reverse();
  }
  return made;
}

// The cavity of an open sharp shell as what lies on the inside of every kept
// face moved in by the wall (mitcad#7296), and of the removed faces (`out`)
// where they are. The geometry kernel's offset intersects the offset of a
// face only with those of the faces beside it along an edge of the body, and
// keeps each edge. Where a face narrows towards one end, its offset can end
// before the end of the wall, and from there on the offsets of the faces on
// both its sides meet each other, along an edge the body has not (the blunt
// trailing edge of a wing section lofted into a sharp one, two narrow faces
// there, under a 2 mm wall): the offset of the end face did not close on one
// model of that loft, and did on another a little different.
//
// Here each moved surface, reaching past its face, is intersected with every
// other, the volumes they make are found, and those on the inside of all the
// faces round them are the cavity: the same surfaces a sharp wall is made of,
// at the wall asked for, so an exact way of its own and no approximation.
// Only for a body whose kept faces meet along sharp convex edges, where that
// is what the inside of the wall is. The removed faces stay where they are,
// so that the cavity ends on them: past them the surfaces of two faces
// that are tangent there (the halves of the blunt edge) go on only as
// extended, and cross each other again.
//
// Null where it cannot be built, or comes nearer to a kept face than the
// wall. `steps` gets each solid's history (a face to its inside).
TopoDS_Shape cavity_between_moved_faces(const TopoDS_Shape& shape, double thickness, const ShapeMap& out,
                                        std::vector<History>& steps) {
  BRep_Builder builder;
  TopoDS_Compound cavity;
  builder.MakeCompound(cavity);
  steps.clear();
  CavityLaps laps;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    const TopoDS_Shape& solid = it.Current();
    const ShapeMap own = faces_of(solid);
    if (own.Extent() > kMostMovedFaces || !kept_edges_convex(solid, out)) {
      return TopoDS_Shape();
    }
    shell_trace("cavity: every one of the " + std::to_string(own.Extent()) +
                " faces moved with the wall intersected with every other");
    const Bnd_Box box = box_of(solid);
    NCollection_List<TopoDS_Shape> moved;
    // (the kept face each comes from; null for a removed face)
    std::vector<TopoDS_Shape> from;
    for (int i = 1; i <= own.Extent(); ++i) {
      throw_if_cancelled();
      const TopoDS_Face& face = TopoDS::Face(own(i));
      const bool open = out.Contains(face);
      const TopoDS_Face made = moved_beyond(face, box, open ? 0.0 : -thickness, 2 * thickness);
      if (made.IsNull()) {
        shell_trace("cavity: a face's surface could not be moved with the wall and extended past the face");
        return TopoDS_Shape();
      }
      moved.Append(made);
      from.push_back(open ? TopoDS_Shape() : TopoDS_Shape(face));
    }
    laps.mark("the faces moved with the wall and extended");
    BOPAlgo_MakerVolume maker;
    OffsetVolumes split;
    const bool made_volumes = volumes_of_faces(moved, 1, true, maker, split);
    laps.mark("the moved faces intersected, and the volumes they make");
    if (!made_volumes) {
      return TopoDS_Shape();
    }
    TopoDS_Compound inside;
    builder.MakeCompound(inside);
    int taken = 0;
    for (TopExp_Explorer v(split.inside, TopAbs_SOLID); v.More(); v.Next()) {
      if (2 * std::abs(solid_volume(v.Current())) > kSliver * face_area(v.Current())) {
        builder.Add(inside, v.Current());
        ++taken;
      }
    }
    shell_trace("cavity: they make " + std::to_string(split.volumes) + " volumes, " + std::to_string(split.kept) +
                " on the inside of the faces round them, " + std::to_string(taken) + " of those no sliver");
    const bool sound = taken > 0 && is_valid(inside);
    laps.mark("their volumes checked");
    if (!sound) {
      return TopoDS_Shape();
    }
    // Nowhere nearer to a kept face than the wall. A pair of faces at a
    // time, only those near enough by their boxes (seconds in one piece on
    // a loft's sides), beside each other; a cancel stops it between two.
    const ShapeMap walls = faces_of(inside);
    std::vector<Bnd_Box> wall_boxes;
    for (int w = 1; w <= walls.Extent(); ++w) {
      wall_boxes.push_back(box_of(walls(w)));
    }
    std::vector<std::pair<TopoDS_Shape, TopoDS_Shape>> pairs;
    for (const TopoDS_Shape& source : from) {
      if (source.IsNull()) {
        continue;
      }
      const Bnd_Box near_source = box_of(source);
      for (int w = 1; w <= walls.Extent(); ++w) {
        if (near_source.Distance(wall_boxes[static_cast<std::size_t>(w - 1)]) < thickness) {
          pairs.emplace_back(source, walls(w));
        }
      }
    }
    // (Below 0: no distance found.)
    std::vector<double> apart(pairs.size(), -1.0);
    std::atomic<bool> nearer{false};
    const double least = thickness * (1.0 - 1.0e-3);
    beside_each_other(pairs.size(), [&](std::size_t k) {
      if (nearer.load()) {
        return;
      }
      throw_if_cancelled();
      const BRepExtrema_DistShapeShape distance(pairs[k].first, pairs[k].second);
      if (distance.IsDone() && distance.NbSolution() > 0) {
        apart[k] = distance.Value();
      }
      if (apart[k] < least) {
        nearer.store(true);
      }
    });
    laps.mark("the wall between them and the kept faces measured");
    if (nearer.load()) {
      double nearest = std::numeric_limits<double>::infinity();
      for (const double value : apart) {
        nearest = value < 0.0 ? nearest : std::min(nearest, value);
      }
      shell_trace("cavity: what they hold comes " +
                  (nearest < least ? std::to_string(nearest) : std::string("an unknown distance")) +
                  " from a kept face, nearer than the wall");
      return TopoDS_Shape();
    }
    const History history = new BRepTools_History();
    std::size_t k = 0;
    for (const TopoDS_Shape& face : moved) {
      const TopoDS_Shape& source = from[k++];
      if (source.IsNull()) {
        continue;
      }
      const NCollection_List<TopoDS_Shape>& pieces = maker.Modified(face);
      if (pieces.IsEmpty() && walls.Contains(face)) {
        history->AddGenerated(source, face);
      }
      for (const TopoDS_Shape& piece : pieces) {
        if (walls.Contains(piece)) {
          history->AddGenerated(source, piece);
        }
      }
    }
    steps.push_back(history);
    for (TopExp_Explorer v(inside, TopAbs_SOLID); v.More(); v.Next()) {
      builder.Add(cavity, v.Current());
    }
  }
  return cavity;
}

// "A, B, C, D and 3 more".
std::string listed(const std::vector<std::string>& names) {
  constexpr std::size_t kShown = 4;
  std::string out;
  for (std::size_t i = 0; i < names.size() && i < kShown; ++i) {
    if (i > 0) {
      out += i + 1 == names.size() ? " and " : ", ";
    }
    out += names[i];
  }
  if (names.size() > kShown) {
    out += " and " + std::to_string(names.size() - kShown) + " more";
  }
  return out;
}

std::string faces_phrase(const std::vector<std::string>& names) {
  return (names.size() == 1 ? "face " : "faces ") + listed(names);
}

// The faces in plain words for the person, "a face", "3 faces"
// (mitcad#1612): their names are for agents (faces_phrase), the faces
// painted (face_places).
std::string faces_counted(const std::vector<std::string>& names) {
  return names.size() == 1 ? std::string("a face") : std::to_string(names.size()) + " faces";
}

std::vector<ErrorPlace> face_places(const std::vector<std::string>& names) {
  std::vector<ErrorPlace> places;
  for (const std::string& name : names) {
    places.push_back(face_place(name));
  }
  return places;
}

// How far the face is from the faces, and the faces nearest to it (those
// at the nearest points, or round them where they are on edges or
// vertices). Infinite when the geometry kernel finds no distance; an error
// it raises goes on (the cavity's depth depends on it, mitcad#6268).
// `to_faces` measures to `faces`.
std::pair<double, std::vector<TopoDS_Shape>> nearest_faces(const TopoDS_Shape& face, const TopoDS_Compound& faces,
                                                           DistanceTo& to_faces) {
  std::pair<double, std::vector<TopoDS_Shape>> out{std::numeric_limits<double>::infinity(), {}};
  const BRepExtrema_DistShapeShape& distance = to_faces.measure(face);
  if (!distance.IsDone() || distance.NbSolution() == 0) {
    return out;
  }
  out.first = distance.Value();
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> around;
  TopExp::MapShapesAndAncestors(faces, TopAbs_EDGE, TopAbs_FACE, around);
  TopExp::MapShapesAndAncestors(faces, TopAbs_VERTEX, TopAbs_FACE, around);
  ShapeMap found;
  for (int i = 1; i <= distance.NbSolution(); ++i) {
    const TopoDS_Shape support = distance.SupportOnShape2(i);
    if (support.ShapeType() == TopAbs_FACE) {
      found.Add(support);
    } else if (around.Contains(support)) {
      for (const TopoDS_Shape& f : around.FindFromKey(support)) {
        found.Add(f);
      }
    }
  }
  for (int i = 1; i <= found.Extent(); ++i) {
    out.second.push_back(found(i));
  }
  return out;
}

// The most roundings the cavity's first offset may turn over (mitcad#7190,
// where it is used).
constexpr int kMostTurnedOver = 64;

// Points per axis of the box the hollowed body is probed at for solid
// left where the void belongs.
constexpr int kProbes = 8;

// The most faces of a hollowed body whose layers of those points are looked
// at beside each other, each with classifiers of its own: a classifier holds
// an intersector of every face.
constexpr int kMostFacesInLayers = 500;

// Classifies points against the solids of a shape, each solid's
// classifier loaded once.
class Inside {
public:
  explicit Inside(const TopoDS_Shape& shape) {
    for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
      m_solids.push_back(std::make_unique<BRepClass3d_SolidClassifier>(it.Current()));
    }
  }

  bool holds(const gp_Pnt& point) {
    for (const std::unique_ptr<BRepClass3d_SolidClassifier>& solid : m_solids) {
      solid->Perform(point, kTolerance);
      if (solid->State() == TopAbs_IN) {
        return true;
      }
    }
    return false;
  }

private:
  std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>> m_solids;
};

// Whether the hollowed body is still solid where the void belongs
// (mitcad#2968): at a point of the body further than twice the wall (and
// the margin) from every kept face, each face nearest to it one whose inside
// of the wall is in the result (a face left solid, whose part the cavity
// leaves out, does not count). Under the Sharp type the inside of the wall
// meets in corners past the body's concave edges, further than twice the
// wall where the faces there meet at a sharp angle: a point nearest to an
// edge or a vertex does not count there either. The points are those of a
// grid over the body's box. A 120-bore drum whose bores' walls cross near
// their inner ends gave a kernel offset that crosses itself; the body less
// that cavity was solid at its centre, 30 mm from every bore. With
// `every_face`, every kept face counts as one whose wall the result has: a
// cavity that hollowed nothing leaves the body as it was, and the wall does
// not fit under its faces only where it has no such point (mitcad#2968: a
// cylinder 1200 across hollowed 72, whose cavity came out empty after its
// thin parts were split off wrongly). The point is then one further than the
// wall and the margin (not twice the wall) from every kept face: any such
// point lies in the void under either join type, so a body with room for a
// void is never judged to have none (mitcad#4370: a plate 1 mm thick with
// holes 0.6 apart, shelled 0.24, whose deepest point is 0.5 in, was refused
// as having nothing to hollow, and the cavity with the holes filled was
// never tried).
bool solid_where_void_belongs(const std::string& feature, const Shape& body, const std::set<int>& removed,
                              double thickness, GeomAbs_JoinType join, const Shape& hollowed,
                              bool every_face = false) {
  Bnd_Box box;
  BRepBndLib::Add(body.occt(), box);
  if (box.IsVoid()) {
    return false;
  }
  double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
  box.Get(x1, y1, z1, x2, y2, z2);
  const double margin = 0.25 * thickness;
  const double least_width = std::min({x2 - x1, y2 - y1, z2 - z1});
  // A thin closed body can have room for a cavity even when no point can
  // be more than two wall thicknesses from its faces. Use the existing
  // every-face check in that case, so a partial cavity cannot mask solid
  // material where the void belongs.
  every_face = every_face || (removed.empty() && least_width < 2 * (2 * thickness + margin));
  const double far = every_face ? thickness + margin : 2 * thickness + margin;
  if ((!every_face || removed.empty()) && least_width < 2 * far) {
    return false;
  }
  BRep_Builder builder;
  TopoDS_Compound walled;
  builder.MakeCompound(walled);
  ShapeMap with_wall;
  ShapeMap kept;
  for (int f = 0; f < body.face_count(); ++f) {
    if (removed.count(f) > 0) {
      continue;
    }
    kept.Add(body.face(f));
    builder.Add(walled, body.face(f));
    bool offset = every_face || body.face_names(f).empty();
    for (const std::string& name : body.face_names(f)) {
      offset = offset || !hollowed.find_faces(face_name(feature, "offset", name)).empty();
    }
    if (offset) {
      with_wall.Add(body.face(f));
    }
  }
  if (with_wall.IsEmpty()) {
    return false;
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> around;
  TopExp::MapShapesAndAncestors(walled, TopAbs_EDGE, TopAbs_FACE, around);
  TopExp::MapShapesAndAncestors(walled, TopAbs_VERTEX, TopAbs_FACE, around);
  const auto probe = [&](int i, int j, int k) {
    return gp_Pnt(x1 + (x2 - x1) * (i + 0.5) / kProbes, y1 + (y2 - y1) * (j + 0.5) / kProbes,
                  z1 + (z2 - z1) * (k + 0.5) / kProbes);
  };
  // Whether the point is one where the void belongs and the result solid
  // (`found`: where, for the trace). The body is asked first: it has fewer
  // faces than the result, whose insides of the wall are slow to meet with a
  // line on a loft's sides, and a grid over the box has many points outside
  // the body (mitcad#7296: 43 s for a wing section's result of 11 faces).
  const auto void_belongs_at = [&](const gp_Pnt& point, Inside& in_body, Inside& in_result,
                                   DistanceTo& to_walled, std::string& found) {
    throw_if_cancelled();
    if (!in_body.holds(point) || !in_result.holds(point)) {
      return false;
    }
    const BRepExtrema_DistShapeShape& distance = to_walled.measure(point);
    if (!distance.IsDone() || distance.NbSolution() == 0 || !(distance.Value() > far)) {
      return false;
    }
    bool counts = true;
    for (int s = 1; s <= distance.NbSolution() && counts; ++s) {
      const TopoDS_Shape support = distance.SupportOnShape2(s);
      if (support.ShapeType() == TopAbs_FACE) {
        counts = with_wall.Contains(support);
      } else if (join == GeomAbs_Intersection || !around.Contains(support)) {
        counts = false;
      } else {
        for (const TopoDS_Shape& face : around.FindFromKey(support)) {
          counts = counts && with_wall.Contains(face);
        }
      }
    }
    if (counts) {
      char at[96];
      std::snprintf(at, sizeof at, "(%.3f, %.3f, %.3f), %.3f mm from the nearest face", point.X(), point.Y(),
                    point.Z(), distance.Value());
      found = at;
    }
    return counts;
  };
  if (!every_face) {
    // The layers of the grid beside each other. The first point in the
    // grid's order is the one told, as one after the other: a layer stops
    // only for one before it.
    const int jobs = hollowed.face_count() <= kMostFacesInLayers ? kProbes : 1;
    const int layers = kProbes / jobs;
    std::vector<std::string> found(static_cast<std::size_t>(jobs));
    std::atomic<int> first{jobs};
    beside_each_other(static_cast<std::size_t>(jobs), [&](std::size_t job) {
      const int at = static_cast<int>(job);
      Inside in_body(body.occt());
      Inside in_result(hollowed.occt());
      DistanceTo to_walled(walled);
      for (int i = at * layers; i < (at + 1) * layers; ++i) {
        for (int j = 0; j < kProbes; ++j) {
          for (int k = 0; k < kProbes; ++k) {
            if (first.load() < at) {
              return;
            }
            if (void_belongs_at(probe(i, j, k), in_body, in_result, to_walled, found[job])) {
              int before = first.load();
              while (at < before && !first.compare_exchange_weak(before, at)) {
              }
              return;
            }
          }
        }
      }
    });
    if (first.load() == jobs) {
      return false;
    }
    shell_trace("cavity: the result is solid where the void belongs, at " +
                found[static_cast<std::size_t>(first.load())]);
    return true;
  }
  // With `every_face` every kept face counts, whatever is nearest of it: a
  // point of the body further than that from every kept face lies in the
  // void under either shell type. Each face is measured only where its box,
  // grown by that distance, holds the point, and the first face nearer than
  // that ends it (the body's faces are many where it is threaded, and each
  // measure to a thread's face is slow).
  Inside in_result(hollowed.occt());
  Inside in_body(body.occt());
  std::vector<std::pair<Bnd_Box, TopoDS_Shape>> near_boxes;
  for (int i = 1; i <= kept.Extent(); ++i) {
    Bnd_Box face_box;
    BRepBndLib::Add(kept(i), face_box);
    face_box.Enlarge(far);
    near_boxes.emplace_back(face_box, kept(i));
  }
  // (Measured first, classified last: a point is classified against a
  // threaded body slowly, a thread's faces crossing every ray.)
  const auto deep_at = [&](const gp_Pnt& point) {
    throw_if_cancelled();
    const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
    for (const auto& [face_box, face] : near_boxes) {
      if (face_box.IsOut(point)) {
        continue;
      }
      BRepExtrema_DistShapeShape distance(vertex, face);
      if (!distance.IsDone() || distance.NbSolution() == 0 || !(distance.Value() > far)) {
        return false;
      }
    }
    if (!in_body.holds(point) || !in_result.holds(point)) {
      return false;
    }
    char at[64];
    std::snprintf(at, sizeof at, "(%.3f, %.3f, %.3f)", point.X(), point.Y(), point.Z());
    shell_trace(std::string("cavity: the body is further than the wall from every kept face at ") + at);
    return true;
  };
  for (int i = 0; i < kProbes; ++i) {
    for (int j = 0; j < kProbes; ++j) {
      for (int k = 0; k < kProbes; ++k) {
        if (deep_at(probe(i, j, k))) {
          return true;
        }
      }
    }
  }
  // Also the points under the kept faces' samples, a little deeper than that
  // and twice as deep along their normals: a grid over the box misses a body
  // thin beside its size (a ring 1 mm thick and 1000 mm across).
  for (int f = 0; f < body.face_count(); ++f) {
    if (removed.count(f) > 0) {
      continue;
    }
    for (const Sample& sample : samples(body.face(f))) {
      for (const double depth : {1.1 * far, 2.0 * far}) {
        if (deep_at(sample.point.Translated(gp_Vec(sample.normal) * -depth))) {
          return true;
        }
      }
    }
  }
  return false;
}

// A cut of the body along a cylinder (mitcad#2968): a bore, a blind hole or
// a notch, its faces on one cylinder with the material outside it, and the
// flat floors across its ends.
struct CylinderCut {
  // The cylinder's axis and radius.
  gp_Ax1 axis;
  double radius = 0.0;
  // The cut's faces on the cylinder and its floors (indices into the body).
  std::vector<int> walls;
  std::vector<int> floors;
  // How far the cut runs along the axis (from the axis's location), and
  // whether a floor closes it there (else it is open past the body).
  double from = 0.0;
  double to = 0.0;
  bool floor_from = false;
  bool floor_to = false;
  // A removed face among its floors: no cut to fill.
  bool open = false;
  // The angle its faces on the cylinder span (radians).
  double span = 0.0;
};

// A quarter turn, a little more (CylinderCut::span): what a concave
// rounding in a right-angled corner spans.
constexpr double kQuarterRound = 0.5 * 3.14159265358979323846 * (1.0 + 1.0e-6);

// The largest tolerance of the face's edges and vertices: how far the
// points along its edges may lie from where its surfaces meet
// (mitcad#4422).
double boundary_tolerance(const TopoDS_Shape& face) {
  double tolerance = 0.0;
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
  }
  for (TopExp_Explorer v(face, TopAbs_VERTEX); v.More(); v.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
  }
  return tolerance;
}

// Points along the face's edges, for its extent.
std::vector<gp_Pnt> edge_points(const TopoDS_Shape& face) {
  std::vector<gp_Pnt> points;
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    constexpr int kSteps = 8;
    for (int k = 0; k <= kSteps; ++k) {
      points.push_back(curve.Value(curve.FirstParameter() +
                                   (curve.LastParameter() - curve.FirstParameter()) * k / kSteps));
    }
  }
  return points;
}

// The body's cuts along cylinders, of the kept faces: each cylinder face
// whose material is outside it, with the other faces on the same cylinder,
// and the planar faces beside them across the axis at their ends, all of
// whose boundary lies within the cylinder (a hole's flat bottom).
std::vector<CylinderCut> cylinder_cuts(const Shape& body, const std::set<int>& removed) {
  std::vector<CylinderCut> cuts;
  for (int f = 0; f < body.face_count(); ++f) {
    if (removed.count(f) > 0) {
      continue;
    }
    const TopoDS_Face& face = body.face(f);
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() != GeomAbs_Cylinder) {
      continue;
    }
    const gp_Cylinder cylinder = surface.Cylinder();
    // The face's normal out of the material points to the axis: the
    // material is outside the cylinder.
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    gp_Pnt point;
    gp_Vec du, dv;
    surface.D1(0.5 * (u0 + u1), 0.5 * (v0 + v1), point, du, dv);
    gp_Vec normal = du.Crossed(dv);
    if (normal.Magnitude() < 1.0e-12) {
      continue;
    }
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    const gp_Lin line(cylinder.Axis());
    const gp_Vec to_axis(point, ElCLib::Value(ElCLib::Parameter(line, point), line));
    if (!(normal.Dot(to_axis) > 0.0)) {
      continue;
    }
    const double tolerance = kTolerance * std::max(1.0, cylinder.Radius());
    CylinderCut* same = nullptr;
    for (CylinderCut& cut : cuts) {
      if (std::abs(cut.radius - cylinder.Radius()) < tolerance &&
          cut.axis.Direction().IsParallel(cylinder.Axis().Direction(), 1.0e-9) &&
          gp_Lin(cut.axis).Distance(cylinder.Location()) < tolerance) {
        same = &cut;
        break;
      }
    }
    if (same == nullptr) {
      cuts.emplace_back();
      same = &cuts.back();
      same->axis = cylinder.Axis();
      same->radius = cylinder.Radius();
    }
    same->walls.push_back(f);
    same->span += u1 - u0;
  }
  const EdgeFaces edge_faces(body);
  for (CylinderCut& cut : cuts) {
    const gp_Dir& direction = cut.axis.Direction();
    const gp_Pnt& origin = cut.axis.Location();
    const auto along = [&](const gp_Pnt& p) { return gp_Vec(origin, p).Dot(gp_Vec(direction)); };
    cut.from = std::numeric_limits<double>::infinity();
    cut.to = -std::numeric_limits<double>::infinity();
    for (const int w : cut.walls) {
      for (const gp_Pnt& p : edge_points(body.face(w))) {
        cut.from = std::min(cut.from, along(p));
        cut.to = std::max(cut.to, along(p));
      }
    }
    // (mitcad#4422) The wall's edges are where the body says they are
    // within their own tolerances, which may be larger than kTolerance
    // where a hole breaks through a side by a slit (its knife edges along
    // the cylinder are the kernel's approximations of where the cylinder
    // crosses the side, and may end a little off the floor's plane).
    double wall_slack = kTolerance * std::max(1.0, cut.radius);
    for (const int w : cut.walls) {
      wall_slack = std::max(wall_slack, boundary_tolerance(body.face(w)));
    }
    std::set<int> seen(cut.walls.begin(), cut.walls.end());
    for (const int w : cut.walls) {
      for (TopExp_Explorer e(body.face(w), TopAbs_EDGE); e.More(); e.Next()) {
        const int edge = body.edge_index(e.Current());
        if (edge < 0) {
          continue;
        }
        for (const int g : edge_faces.at(edge)) {
          if (!seen.insert(g).second) {
            continue;
          }
          const std::optional<gp_Pln> plane = face_plane(body.face(g));
          if (!plane || !plane->Axis().Direction().IsParallel(direction, 1.0e-9)) {
            continue;
          }
          // The floor's level along the axis: its plane's, which its edges'
          // points (on the plane within their tolerances) only approximate.
          const double slack = std::max(wall_slack, boundary_tolerance(body.face(g)));
          const double at = along(plane->Location());
          bool within = true;
          bool any = false;
          for (const gp_Pnt& p : edge_points(body.face(g))) {
            within = within && gp_Lin(cut.axis).Distance(p) < cut.radius + slack && std::abs(along(p) - at) < slack;
            any = true;
          }
          if (!within || !any) {
            continue;
          }
          // The floor's normal out of the material (face_plane's) points
          // into the cut. The cut then ends at the floor's plane.
          const bool up = plane->Axis().Direction().Dot(direction) > 0.0;
          if (up && std::abs(at - cut.from) < slack) {
            cut.floor_from = true;
            cut.from = at;
          } else if (!up && std::abs(at - cut.to) < slack) {
            cut.floor_to = true;
            cut.to = at;
          } else {
            continue;
          }
          cut.floors.push_back(g);
          cut.open = cut.open || removed.count(g) > 0;
        }
      }
    }
  }
  // Only cuts more than a quarter round: a concave rounding in a corner (a
  // cylinder with the material outside it too, a quarter round) is no cut
  // the filled body less its cylinder gives back, and is not tried. A notch
  // whose axis lies on a rounded rim spans a little less than half a turn
  // (mitcad#3787: before, only cuts at least half round were tried, and
  // such a notch beside the rim's seam was left to the kernel's offset,
  // which fails there); shell_by_filled_cuts takes a fill only where the
  // filled body less the cylinders gives the body back exactly.
  cuts.erase(std::remove_if(cuts.begin(), cuts.end(),
                            [](const CylinderCut& cut) { return cut.open || !(cut.span > kQuarterRound); }),
             cuts.end());
  return cuts;
}

// The cut's cylinder, running past the body where no floor closes it
// (`past` along the axis from the body's extent `[low, high]`), and grown
// by `grow` all round (sharp joins: its floors moved out by as much;
// rounded joins: the rims of its floors rounded).
TopoDS_Shape cut_cylinder(const CylinderCut& cut, double low, double high, double past, double grow,
                          GeomAbs_JoinType join) {
  const double start = cut.floor_from ? cut.from : std::min(cut.from, low) - past;
  const double end = cut.floor_to ? cut.to : std::max(cut.to, high) + past;
  const gp_Dir& direction = cut.axis.Direction();
  const auto at = [&](double t) { return cut.axis.Location().Translated(gp_Vec(direction) * t); };
  const auto cylinder = [&](double radius, double a, double b) {
    return BRepPrimAPI_MakeCylinder(gp_Ax2(at(a), direction), radius, b - a).Shape();
  };
  if (grow <= 0.0) {
    return cylinder(cut.radius, start, end);
  }
  const double below = cut.floor_from ? grow : 0.0;
  const double above = cut.floor_to ? grow : 0.0;
  if (join != GeomAbs_Arc || (!cut.floor_from && !cut.floor_to)) {
    return cylinder(cut.radius + grow, start - below, end + above);
  }
  // The points within `grow` of the floor's rim. Where the wall is as wide
  // as the cut's radius or wider (mitcad#4517: the holes of a pattern 1.6
  // across under a wall of 0.96), the torus round the rim crosses its own
  // axis (a spindle torus, which makes no valid solid); its outer half (the
  // points of the tube at least the cut's radius from the axis) is the part
  // the cylinders do not hold, and the floor's grown rim all the same: the
  // tube's inner half lies within the cut's cylinder run on by `grow` past
  // the floor. Checked against the geometry kernel's own offset with every
  // offset face intersected with every other: the same cavity.
  const auto rim = [&](double t) {
    const gp_Ax2 frame(at(t), direction);
    if (grow < cut.radius) {
      return BRepPrimAPI_MakeTorus(frame, cut.radius, grow).Shape();
    }
    const double quarter = 0.5 * std::acos(-1.0);
    return BRepPrimAPI_MakeTorus(frame, cut.radius, grow, -quarter, quarter).Shape();
  };
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(cylinder(cut.radius + grow, start, end));
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(cylinder(cut.radius, start - below, end + above));
  if (cut.floor_from) {
    tools.Append(rim(start));
  }
  if (cut.floor_to) {
    tools.Append(rim(end));
  }
  BRepAlgoAPI_Fuse fuse;
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  build(fuse);
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  return fuse.Shape();
}

// The body's extent along the axis.
std::pair<double, double> extent_along(const TopoDS_Shape& shape, const gp_Ax1& axis) {
  Bnd_Box box;
  BRepBndLib::Add(shape, box);
  double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
  box.Get(x1, y1, z1, x2, y2, z2);
  double low = std::numeric_limits<double>::infinity();
  double high = -std::numeric_limits<double>::infinity();
  for (const double x : {x1, x2}) {
    for (const double y : {y1, y2}) {
      for (const double z : {z1, z2}) {
        const double t = gp_Vec(axis.Location(), gp_Pnt(x, y, z)).Dot(gp_Vec(axis.Direction()));
        low = std::min(low, t);
        high = std::max(high, t);
      }
    }
  }
  return {low, high};
}

// The body with the cuts filled (their faces taken away, the faces round
// them extended over them), with its faces' names, and the removed faces'
// indices in it; null where the cuts cannot be filled so.
ShapePtr filled_cuts(const Shape& body, const std::vector<CylinderCut>& cuts, const std::set<int>& removed,
                     std::set<int>& removed_in_filled) {
  BRepAlgoAPI_Defeaturing defeature;
  defeature.SetShape(body.occt());
  for (const CylinderCut& cut : cuts) {
    for (const int f : cut.walls) {
      defeature.AddFaceToRemove(body.face(f));
    }
    for (const int f : cut.floors) {
      defeature.AddFaceToRemove(body.face(f));
    }
  }
  // (As in faces_taken_away: only all of them filled are of use.)
  defeature.SetStopAtFirstFailure(true);
  defeature.SetRunParallel(false);
  defeature.SetToFillHistory(true);
  build(defeature);
  if (!defeature.IsDone() || defeature.HasErrors() ||
      defeature.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature)) ||
      !is_valid(defeature.Shape())) {
    return nullptr;
  }
  const History history = defeature.History();
  const ShapeMap result_faces = faces_of(defeature.Shape());
  std::vector<Shape::NamedFace> named;
  std::vector<TopoDS_Shape> removed_images;
  for (int f = 0; f < body.face_count(); ++f) {
    for (const TopoDS_Shape& image : face_images({history}, body.face(f), result_faces)) {
      named.push_back({image, body.face_names(f)});
      if (removed.count(f) > 0) {
        removed_images.push_back(image);
      }
    }
  }
  ShapePtr filled = std::make_shared<Shape>(defeature.Shape(), named);
  removed_in_filled.clear();
  for (const TopoDS_Shape& image : removed_images) {
    const int index = filled->face_index(image);
    if (index < 0) {
      return nullptr;
    }
    removed_in_filled.insert(index);
  }
  if (removed_in_filled.size() < removed.size()) {
    return nullptr;
  }
  return filled;
}

// Cuts the solids out of `shape` with `cut` (`fuzzy`: the boolean's fuzzy
// value, none at 0); false where the geometry kernel cannot.
bool cut_solids(BRepAlgoAPI_Cut& cut, const TopoDS_Shape& shape, const TopoDS_Shape& solids, double fuzzy = 0.0) {
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(shape);
  NCollection_List<TopoDS_Shape> tools;
  for (TopExp_Explorer it(solids, TopAbs_SOLID); it.More(); it.Next()) {
    tools.Append(it.Current());
  }
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.SetNonDestructive(true);
  if (fuzzy > 0.0) {
    cut.SetFuzzyValue(fuzzy);
  }
  build(cut);
  return cut.IsDone() && !cut.HasErrors();
}

// The volume of `shape` less the solids (`fuzzy` as in cut_solids), or -1
// where it cannot be made.
double volume_less(const TopoDS_Shape& shape, const TopoDS_Shape& solids, double fuzzy = 0.0) {
  BRepAlgoAPI_Cut cut;
  return cut_solids(cut, shape, solids, fuzzy) ? precise_volume(cut.Shape()) : -1.0;
}

// The volume of the solids `cut` took out of its shape less that shape: the
// other way round, from the intersections the cut has already found
// (mitcad#6070: finding them again took as long as the cut). -1 where it
// cannot be made.
double volume_beyond(const BRepAlgoAPI_Cut& cut) {
  if (cut.DSFiller() == nullptr) {
    return -1.0;
  }
  try {
    BOPAlgo_BOP less;
    less.SetArguments(cut.Arguments());
    less.SetTools(cut.Tools());
    less.SetOperation(BOPAlgo_CUT21);
    interruptible([&](const Message_ProgressRange& range) { less.PerformWithFiller(*cut.DSFiller(), range); });
    return less.HasErrors() || less.Shape().IsNull() ? -1.0 : precise_volume(less.Shape());
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    return -1.0;
  }
}

// precise_volume, once for a body while a CavityMemory lives (mitcad#6070):
// the body left by one part taken away is the body the next is taken from.
double kept_precise_volume(const TopoDS_Shape& shape) {
  if (kept_now == nullptr) {
    return precise_volume(shape);
  }
  for (const std::pair<TopoDS_Shape, double>& known : kept_now->volumes) {
    if (known.first.IsEqual(shape)) {
      return known.second;
    }
  }
  const double volume = precise_volume(shape);
  kept_now->volumes.emplace_back(shape, volume);
  return volume;
}

// The volume `shape` and the solids have in common, or -1 where it cannot
// be made (`fuzzy` as in volume_less).
double volume_in(const TopoDS_Shape& shape, const TopoDS_Shape& solids, double fuzzy = 0.0) {
  BRepAlgoAPI_Common common;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(shape);
  NCollection_List<TopoDS_Shape> tools;
  for (TopExp_Explorer it(solids, TopAbs_SOLID); it.More(); it.Next()) {
    tools.Append(it.Current());
  }
  common.SetArguments(arguments);
  common.SetTools(tools);
  common.SetNonDestructive(true);
  if (fuzzy > 0.0) {
    common.SetFuzzyValue(fuzzy);
  }
  build(common);
  if (!common.IsDone() || common.HasErrors()) {
    return -1.0;
  }
  return precise_volume(common.Shape());
}

// How much the body changes where `after` takes the place of `before`, for
// the checks that what is taken away (a thin part, roundings) holds no more
// than the wall times its area (`allowed`): the difference of the two
// bodies' volumes, and where that is more than `allowed`, the volumes of the
// pieces where they differ (each less the other) by the adaptive
// integration. The fixed-order volume of a body bounded by a long spline is
// off by mm3, by a different amount after each change of a face the spline
// bounds (solid_volume, precise_volume, mitcad#4370), and the face a part
// stands on is extended over its root when the part is taken away: on the
// stress items' plate 1000 across and 1 thick, that noise is more than a
// part under a 0.24 wall is allowed (a ball 0.8 across, 0.24 mm3; a tube
// 0.4 across, 0.6 mm3), and neither was taken away (mitcad#4466). The
// pieces are small, bounded by the part's own faces and the extended one,
// not by the spline. Where they cannot be made, the difference of the
// volumes stands. So does it where the pieces do not account for it: what
// they add less what they take differs from the change of the volume, by
// either integration, by more than that change is known to (the body
// without the faces is then not what the pieces say: the geometry kernel's
// removal of faces can come back as another body, mitcad#2968, or one
// turned inside out, whose pieces the booleans do not measure; checked
// together with the part at a corner, mitcad#4467, the pieces alone let a
// hexagonal cap on a flange come back solid). The change is known to a ten-thousandth of the body
// (3.5 mm3 in 160 921 was a cut's, mitcad#4370) where the two
// integrations agree on both bodies, and only to their disagreement where
// they do not: on the plate above, the fixed-order volumes said 94 mm3
// for the ball's 0.134 (mitcad#4466). The bodies of planes, cylinders and
// roundings the integrations agree on are judged as before.
//
// (mitcad#6070) Only whether the change is more than `allowed` counts: once
// the pieces found hold more than that, neither the other pieces nor the
// volumes of the whole bodies can change the answer, and they are not
// measured (a removal that came back as another body, its pieces the whole
// body twice over, took two more booleans' and three more integrations' time
// than that). What is added is measured first from the intersections of what
// is taken; an answer that would refuse the change is never given on that
// alone, but on the boolean of its own as before.
double measured_change(const TopoDS_Shape& before, const TopoDS_Shape& after, double allowed) {
  const double before_volume = solid_volume(before);
  const double after_volume = solid_volume(after);
  const double whole = std::abs(after_volume - before_volume);
  if (!(whole > allowed)) {
    return whole;
  }
  const auto more = [&](double pieces) {
    if (shell_tracing()) {
      char line[256];
      std::snprintf(line, sizeof line,
                    "cavity: the bodies' volumes differ by %.6f mm3, and the pieces where they differ hold %.6f at "
                    "least, more than the %.6f allowed",
                    whole, pieces, allowed);
      shell_trace(line);
    }
    return pieces;
  };
  BRepAlgoAPI_Cut cut;
  const double taken = cut_solids(cut, before, after) ? precise_volume(cut.Shape()) : -1.0;
  if (taken < 0.0) {
    return whole;
  }
  if (taken > allowed) {
    return more(taken);
  }
  const double least = 1.0e-4 * std::max(std::abs(before_volume), std::abs(after_volume));
  for (const bool shared : {true, false}) {
    const double added = shared ? volume_beyond(cut) : volume_less(after, before);
    const double pieces = taken + added;
    if (shared && (added < 0.0 || pieces > allowed)) {
      continue;
    }
    if (added < 0.0) {
      return whole;
    }
    if (pieces > allowed) {
      return more(pieces);
    }
    const double change = added - taken;
    bool accounted = after_volume > 0.0 && std::abs((after_volume - before_volume) - change) <= least;
    double precise_change = 0.0;
    double known = least;
    if (!accounted && after_volume > 0.0) {
      const double before_precise = kept_precise_volume(before);
      const double after_precise = kept_precise_volume(after);
      precise_change = after_precise - before_precise;
      known = least + std::abs(before_volume - before_precise) + std::abs(after_volume - after_precise);
      accounted = after_precise > 0.0 && (std::abs((after_volume - before_volume) - change) <= known ||
                                          std::abs(precise_change - change) <= known);
    }
    if (shared && !accounted) {
      continue;
    }
    if (shell_tracing()) {
      char line[320];
      std::snprintf(line, sizeof line,
                    "cavity: the bodies' volumes differ by %.6f mm3 (adaptive: %.6f), the pieces where they differ "
                    "hold %.6f (%.6f taken, %.6f added; %.6f allowed; the change known to %.6f)%s",
                    whole, precise_change, pieces, taken, added, allowed, known,
                    accounted ? "" : ", which do not account for the difference");
      shell_trace(line);
    }
    return accounted ? pieces : whole;
  }
  return whole;
}

// measured_change, or what an earlier cavity of the shell had for the same
// two bodies (CavityMemory, mitcad#6070).
double volume_change(const TopoDS_Shape& before, const TopoDS_Shape& after, double allowed) {
  if (kept_now == nullptr) {
    return measured_change(before, after, allowed);
  }
  for (const CavityKept::Change& known : kept_now->changes) {
    if (known.cavity < kept_now->cavity && known.allowed == allowed && known.before.IsEqual(before) &&
        known.after.IsEqual(after)) {
      return known.change;
    }
  }
  const double change = measured_change(before, after, allowed);
  kept_now->changes.push_back(CavityKept::Change{kept_now->cavity, before, after, allowed, change});
  return change;
}

// The cuts filled before the cavity was built (mitcad#2968): the body as it
// is, its removed faces, and the cuts' cylinders grown by the wall, their
// faces named as the inside of the wall of the cut's faces (null: none).
// `within` holds the balls the cavity is kept inside of, each the ball the
// body lies in shrunk by the wall (mitcad#4426), their faces named as the
// inside of the wall of the body's faces on that ball.
struct FilledCuts {
  const Shape* body = nullptr;
  const std::set<int>* removed = nullptr;
  ShapePtr grown;
  std::vector<ShapePtr> within;
  // Faces of the body as it is taken away before its cuts were filled
  // (WithoutRoundings): the cavity keeps the wall from them too.
  std::vector<TopoDS_Shape> taken;
};

// The body without its convex roundings no wider than the wall, as the
// cavity of the body as it is took them away (mitcad#6327), for the cavity
// with the body's cuts filled: null where that cavity did not come to it, or
// had changed the body before, or a rounding is wider than the wall
// somewhere (its inside is not the same without it).
struct WithoutRoundings {
  // A copy of its own (an offset widens its input's tolerances), its faces
  // named as those of the body they came from.
  ShapePtr shape;
  // The removed faces' indices in it.
  std::set<int> removed;
  // The roundings: faces of the body.
  std::vector<TopoDS_Shape> roundings;
};

// WithoutRoundings of the body and `plain`, the body without `roundings`
// (`history` from the one to the other); without a shape where a removed
// face has no place in it.
WithoutRoundings without_roundings(const Shape& body, const std::set<int>& removed, const TopoDS_Shape& plain,
                                   const History& history, const std::vector<TopoDS_Shape>& roundings) {
  WithoutRoundings out;
  const ShapeMap all = faces_of(plain);
  std::vector<Shape::NamedFace> named;
  std::vector<TopoDS_Shape> opened;
  for (int f = 0; f < body.face_count(); ++f) {
    const std::vector<TopoDS_Shape> images = face_images({history}, body.face(f), all);
    if (removed.count(f) > 0 && images.empty()) {
      return out;
    }
    for (const TopoDS_Shape& image : images) {
      named.push_back({image, body.face_names(f)});
      if (removed.count(f) > 0) {
        opened.push_back(image);
      }
    }
  }
  const Shape shape(plain, named);
  for (const TopoDS_Shape& image : opened) {
    const int index = shape.face_index(image);
    if (index < 0) {
      return out;
    }
    out.removed.insert(index);
  }
  // (The copy has the same face numbers.)
  out.shape = working_copy(shape);
  out.roundings = roundings;
  return out;
}

// The named cavity kept inside the solid, the names carried; null where the
// geometry kernel cannot intersect them.
ShapePtr kept_within(const Shape& cavity, const Shape& solid) {
  BRepAlgoAPI_Common common;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(cavity.occt());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(solid.occt());
  common.SetArguments(arguments);
  common.SetTools(tools);
  common.SetNonDestructive(true);
  build(common);
  if (!common.IsDone() || common.HasErrors() || !TopExp_Explorer(common.Shape(), TopAbs_SOLID).More()) {
    return nullptr;
  }
  FaceNamer namer(common.Shape());
  namer.carry(common, cavity);
  namer.carry(common, solid);
  return namer.shape();
}

// The named cavity less the grown cuts, the names carried; null where the
// geometry kernel cannot cut them out of it.
ShapePtr less_grown(const Shape& cavity, const Shape& grown) {
  BRepAlgoAPI_Cut cut;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(cavity.occt());
  NCollection_List<TopoDS_Shape> tools;
  for (TopExp_Explorer it(grown.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    tools.Append(it.Current());
  }
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.SetNonDestructive(true);
  build(cut);
  if (!cut.IsDone() || cut.HasErrors() || !TopExp_Explorer(cut.Shape(), TopAbs_SOLID).More()) {
    return nullptr;
  }
  FaceNamer namer(cut.Shape());
  namer.carry(cut, cavity);
  namer.carry(cut, grown);
  return namer.shape();
}

// shell_by_cavity on `body`; with `cuts`, `body` is the body with its cuts
// filled, the cavity built on it loses the grown cuts, and the rest (the
// hollowing, its checks and notes) is done on the body as it is. `without`
// (null: not asked) gets the body without its roundings no wider than the
// wall, where the cavity takes them away.
ShapePtr cavity_shell_of(const std::string& feature, const Shape& body, const std::set<int>& removed,
                         double thickness, GeomAbs_JoinType join, const Shape& from, const FilledCuts* cuts,
                         WithoutRoundings* without = nullptr) {
  cavity_offsets_run = 0;
  const Shape& own = cuts != nullptr ? *cuts->body : body;
  const std::set<int>& own_removed = cuts != nullptr ? *cuts->removed : removed;
  const double margin = 0.25 * thickness;
  // The faces' names, for the trace.
  const auto named = [&body](const auto& faces) {
    std::string out;
    for (const int f : faces) {
      out += (out.empty() ? "" : ", ") + primary_name(body, f);
    }
    return "[" + out + "]";
  };
  CavityLaps laps;
  try {
    const Thinness thin = thinness(body, removed, thickness);
    laps.mark("the body's thinness measured");
    if (shell_tracing()) {
      std::string pairs;
      for (const auto& [a, b] : thin.pairs) {
        pairs += (pairs.empty() ? "" : ", ") + primary_name(body, a) + " / " + primary_name(body, b);
      }
      shell_trace("cavity: " + std::to_string(body.face_count()) + " faces, removed " + named(removed) +
                  "; plates [" + pairs + "]; thin " + named(thin.thin) + "; under removed " +
                  named(thin.under_removed) + "; removed faces out by " + std::to_string(thin.push));
    }

    // The trimmed body less the solids, the faces they leave merged into
    // those beside them (the removed faces' edges kept; where `seams` holds
    // faces, only across the edges on them).
    std::vector<History> steps;
    TopoDS_Shape trimmed = body.occt();
    const auto cut_away = [&](const std::vector<TopoDS_Shape>& solids, const TopoDS_Shape& seams) {
      BRepAlgoAPI_Cut cut;
      NCollection_List<TopoDS_Shape> arguments;
      arguments.Append(trimmed);
      NCollection_List<TopoDS_Shape> tools;
      for (const TopoDS_Shape& solid : solids) {
        tools.Append(solid);
      }
      cut.SetArguments(arguments);
      cut.SetTools(tools);
      cut.SetNonDestructive(true);
      build(cut);
      if (!cut.IsDone() || cut.HasErrors() || !TopExp_Explorer(cut.Shape(), TopAbs_SOLID).More()) {
        return false;
      }
      std::vector<History> through = steps;
      through.push_back(cut.History());
      ShapeUpgrade_UnifySameDomain unify(cut.Shape(), true, true, false);
      for (int f : removed) {
        for (const TopoDS_Shape& image : follow(through, body.face(f))) {
          for (TopExp_Explorer e(image, TopAbs_EDGE); e.More(); e.Next()) {
            unify.KeepShape(e.Current());
          }
        }
      }
      if (!seams.IsNull()) {
        DistanceTo to_seams(seams);
        ShapeMap edges;
        TopExp::MapShapes(cut.Shape(), TopAbs_EDGE, edges);
        for (int i = 1; i <= edges.Extent(); ++i) {
          if (!lies_on(TopoDS::Edge(edges(i)), to_seams)) {
            unify.KeepShape(edges(i));
          }
        }
        ShapeMap vertices;
        TopExp::MapShapes(cut.Shape(), TopAbs_VERTEX, vertices);
        for (int i = 1; i <= vertices.Extent(); ++i) {
          if (!lies_on(TopoDS::Vertex(vertices(i)), to_seams)) {
            unify.KeepShape(vertices(i));
          }
        }
      }
      unify.Build();
      if (unify.Shape().IsNull()) {
        return false;
      }
      through.push_back(unify.History());
      steps = std::move(through);
      trimmed = unify.Shape();
      return true;
    };

    // The thin parts (curved or tapered), with the plates that go with them
    // (plates_of_parts, mitcad#4579).
    std::vector<std::vector<int>> parts = thin_parts(body, thin.thin, removed, thickness);
    std::vector<std::pair<std::pair<int, int>, std::size_t>> part_plates;
    const std::vector<std::pair<int, int>> own_plates =
        plates_of_parts(body, thin.pairs, parts, thickness, part_plates);
    for (const auto& [pair, index] : part_plates) {
      shell_trace("cavity: the plate " + named(std::vector<int>{pair.first, pair.second}) + " goes with the thin part " +
                  named(parts[index]));
    }

    // The body without its plates.
    std::vector<TopoDS_Shape> cut_off = plates(body, own_plates, thickness);
    if (!cut_off.empty() && !cut_away(cut_off, TopoDS_Shape())) {
      shell_trace("cavity: the " + std::to_string(cut_off.size()) + " plates could not be cut off");
      return nullptr;
    }
    if (!cut_off.empty()) {
      for (const auto& [f, g] : thin.pairs) {
        cavity_stop_now.left_solid.insert(primary_name(body, f));
        cavity_stop_now.left_solid.insert(primary_name(body, g));
      }
    }

    // The other thin parts (curved or tapered) taken away, the faces round
    // them extended over their roots: all at once, else each alone.
    std::set<int> taken_away;
    const auto take_away = [&](const std::vector<int>& faces) {
      const ShapeMap all = faces_of(trimmed);
      std::vector<TopoDS_Shape> images;
      for (const int f : faces) {
        for (const TopoDS_Shape& image : face_images(steps, body.face(f), all)) {
          images.push_back(image);
        }
      }
      History history;
      const TopoDS_Shape plain = images.empty() ? TopoDS_Shape() : without_faces(trimmed, images, history);
      if (plain.IsNull()) {
        shell_trace("cavity: the thin part " + named(faces) + " could not be taken away");
        return false;
      }
      // A part no thicker than twice the wall holds less than the wall
      // times the area of its faces: a body that changes by more is not the
      // body without it (mitcad#2968).
      double area = 0.0;
      for (const TopoDS_Shape& image : images) {
        area += face_area(image);
      }
      // (Measured where the bodies differ when their volumes differ by more,
      // volume_change: mitcad#4466.)
      const double allowed = thickness * area + kTolerance;
      if (volume_change(trimmed, plain, allowed) > allowed) {
        shell_trace("cavity: the thin part " + named(faces) +
                    " taken away changes the body by more than the wall times its area");
        return false;
      }
      shell_trace("cavity: the thin part " + named(faces) + " taken away");
      for (const int f : faces) {
        cavity_stop_now.left_solid.insert(primary_name(body, f));
      }
      steps.push_back(history);
      trimmed = plain;
      taken_away.insert(faces.begin(), faces.end());
      return true;
    };
    std::vector<int> every;
    for (const std::vector<int>& part : parts) {
      every.insert(every.end(), part.begin(), part.end());
    }
    if (parts.size() > 1 && !take_away(every)) {
      for (const std::vector<int>& part : parts) {
        take_away(part);
      }
    } else if (parts.size() == 1) {
      take_away(every);
    }
    // The plates of the parts that could not be taken away are cut off as
    // before, and what is left of those parts taken away then (mitcad#4579).
    {
      std::vector<std::pair<int, int>> still;
      std::set<std::size_t> again;
      for (const auto& [pair, index] : part_plates) {
        if (taken_away.count(pair.first) == 0 && taken_away.count(pair.second) == 0) {
          still.push_back(pair);
          again.insert(index);
        }
      }
      const std::vector<TopoDS_Shape> late = plates(body, still, thickness);
      if (!late.empty()) {
        if (!cut_away(late, TopoDS_Shape())) {
          shell_trace("cavity: the " + std::to_string(late.size()) + " plates could not be cut off");
          return nullptr;
        }
        cut_off.insert(cut_off.end(), late.begin(), late.end());
        for (const std::size_t index : again) {
          take_away(parts[index]);
        }
      }
    }

    // (mitcad#4369) A part whose surface, moved the wall into the material,
    // does not meet the moved surface of the face it stands on (a ball
    // joined onto a face, no higher than the wall above it): a sharp inside
    // of the wall has no edge to meet in round its root. The part stays
    // solid: taken away as a thin part is, the face beside it extended over
    // its root, and the cavity built without it, so that the wall is at
    // least the given thickness everywhere and thicker under the part. Grown
    // from a face across such a concave edge, the smaller one first, else
    // the other; the part must change the body by no more than the wall
    // times its area (take_away), which keeps the body's own faces.
    if (join == GeomAbs_Intersection) {
      const std::vector<UnmetSharpEdge> unmet = unmet_sharp_edges(body, removed, thickness);
      for (const UnmetSharpEdge& edge : unmet) {
        if (taken_away.count(edge.a) > 0 || taken_away.count(edge.b) > 0) {
          continue;
        }
        if (crease(edge.edge, body.face(edge.a), body.face(edge.b)) != Crease::Concave) {
          continue;
        }
        std::vector<int> seeds{edge.a, edge.b};
        if (face_area(body.face(edge.b)) < face_area(body.face(edge.a))) {
          std::swap(seeds[0], seeds[1]);
        }
        shell_trace("cavity: the moved surfaces of " + named(seeds) +
                    " do not meet along their edge; the part beyond it left solid");
        for (const int seed : seeds) {
          bool taken = false;
          for (const std::vector<int>& part : thin_parts(body, {seed}, removed, thickness)) {
            const bool fresh =
                std::none_of(part.begin(), part.end(), [&](int f) { return taken_away.count(f) > 0; });
            taken = (fresh && take_away(part)) || taken;
          }
          if (taken) {
            break;
          }
        }
      }
    }

    // The faces of the trimmed body that move out (the removed faces) and
    // those that go deeper (under removed faces).
    const auto images_in = [&](const TopoDS_Shape& shape, const std::vector<History>& through,
                               const std::set<int>& faces) {
      ShapeMap images;
      const ShapeMap all = faces_of(shape);
      for (int f : faces) {
        for (const TopoDS_Shape& image : face_images(through, body.face(f), all)) {
          images.Add(image);
        }
      }
      return images;
    };

    // The faces under removed ones go deeper, so that their offsets do not
    // touch the body; else (where the kernel fails on that) they go as deep
    // as the others, the removed faces out past them.
    std::vector<History> offsets;
    // (mitcad#5269) The hollows of parts built alone (see below), joined to
    // the cavity once its wall is checked: each hollow, the part's solid it
    // was offset from, the steps from the body's faces to that solid's and
    // the offset's history (on to the joined cavity's faces once joined).
    struct PartHollow {
      TopoDS_Shape hollow;
      TopoDS_Shape part;
      std::vector<History> steps;
      std::vector<History> offsets;
    };
    std::vector<PartHollow> part_hollows;
    // Whether the offsets intersect every face's offset with every other
    // (the last resort below, mitcad#2952).
    bool complete = false;
    const auto cavity_of = [&](const TopoDS_Shape& shape, const std::vector<History>& through,
                               const Depths& extra) {
      const ShapeMap out = images_in(shape, through, removed);
      const ShapeMap deeper = images_in(shape, through, thin.under_removed);
      TopoDS_Shape made = offset_inside(shape, thickness, join, out, thin.push, deeper, thickness + margin, extra,
                                        complete, offsets);
      if (made.IsNull() && !deeper.IsEmpty()) {
        made = offset_inside(shape, thickness, join, out, std::max(thin.push, thickness + margin),
                             ShapeMap(), thickness, extra, complete, offsets);
      }
      return made;
    };
    // (mitcad#6807) The body as no offset has touched it yet, for the parts a
    // Sharp wall runs past whole (the last way below): an offset widens the
    // tolerances of the body it runs on, also where it fails.
    std::optional<BodyCopy> untouched;
    if (join == GeomAbs_Intersection) {
      untouched = body_copy(trimmed);
    }
    laps.mark("plates and thin parts taken away");
    // Whether the cavity is the one between the moved faces.
    bool between_moved = false;
    // (mitcad#7190) A rounding tighter than the wall everywhere has no inside:
    // the kernel's offset turns it over, past its neighbours', and the split
    // of the offset's faces where they cross (split_into_volumes) then meets
    // each of them with every face near it: spline offsets that lie almost
    // along each other. With a few that is soon done; on a body with every
    // edge rounded (a reporter's planter: all but 86 of its 506 faces are
    // roundings) it had not ended after 200 s. There the
    // offset is not made of the body with them: they are taken away first, as
    // below where that offset fails (the inside of the wall is the same with
    // them and without them, tight_everywhere).
    int turned_over = 0;
    {
      const ShapeMap opened = images_in(trimmed, steps, removed);
      for (TopExp_Explorer it(trimmed, TopAbs_FACE); it.More(); it.Next()) {
        turned_over +=
            !opened.Contains(it.Current()) && tight_everywhere(TopoDS::Face(it.Current()), thickness) ? 1 : 0;
      }
    }
    TopoDS_Shape cavity;
    if (turned_over > kMostTurnedOver) {
      shell_trace("cavity: " + std::to_string(turned_over) +
                  " roundings the wall's offset would turn over: taken away before an offset is made");
    } else {
      cavity = cavity_of(trimmed, steps, Depths());
    }
    laps.mark("the first offset, whole");
    if (cavity.IsNull() && !cut_off.empty()) {
      // What the plates leave of the faces they cut, lying wholly between
      // the two faces of a plate (mitcad#4427): the part of a pad below the
      // plate cut off, where the pad's sides run on down past the face it
      // stands on (a ball's flat moved out past a pad near its edge, the
      // pad's corner outside the ball below the flat). It is no thicker
      // than the wall but no ray finds it thin (its sides meet at a corner,
      // and rays from them run on into the body); the inward offset with it
      // is invalid. Taken away as the thin parts are, the faces round it
      // extended over it; it stays solid in the shell.
      const auto within_a_plate = [&](const TopoDS_Shape& face) {
        const std::vector<Sample> points = samples(TopoDS::Face(face));
        if (points.empty()) {
          return false;
        }
        for (const auto& [f, g] : thin.pairs) {
          const gp_Pln a = *face_plane(body.face(f));
          const gp_Pln b = *face_plane(body.face(g));
          const gp_Vec normal(a.Axis().Direction());
          const double gap = std::abs(gp_Vec(a.Location(), b.Location()).Dot(normal));
          const bool between = std::all_of(points.begin(), points.end(), [&](const Sample& sample) {
            const double to_a = std::abs(gp_Vec(a.Location(), sample.point).Dot(normal));
            const double to_b = std::abs(gp_Vec(b.Location(), sample.point).Dot(normal));
            return to_a + to_b <= gap + kTolerance;
          });
          if (between) {
            return true;
          }
        }
        return false;
      };
      std::vector<int> left_over;
      const ShapeMap all = faces_of(trimmed);
      for (int g = 0; g < body.face_count(); ++g) {
        if (removed.count(g) > 0) {
          continue;
        }
        const std::vector<TopoDS_Shape> images = face_images(steps, body.face(g), all);
        if (images.empty() || (images.size() == 1 && images.front().IsSame(body.face(g)))) {
          continue; // cut away whole, or not cut
        }
        if (std::all_of(images.begin(), images.end(), within_a_plate)) {
          left_over.push_back(g);
        }
      }
      shell_trace("cavity: the offset failed; " + std::to_string(left_over.size()) +
                  " faces the plates leave between their faces to take away");
      // Kept only where the cavity then builds: otherwise the steps below
      // go on from the body as it was (GitHub #642's cone with five
      // notches, which a step below shells, failed at a corner of a notch
      // when they went on from the body with these faces taken away).
      const TopoDS_Shape trimmed_before = trimmed;
      const std::vector<History> steps_before = steps;
      const std::set<int> taken_before = taken_away;
      if (!left_over.empty() && take_away(left_over)) {
        cavity = cavity_of(trimmed, steps, Depths());
        if (cavity.IsNull()) {
          shell_trace("cavity: the offset failed with them taken away too; they stay");
          trimmed = trimmed_before;
          steps = steps_before;
          taken_away = taken_before;
        }
      }
    }
    if (cavity.IsNull()) {
      // The thin parts that could not be taken away (no face round them
      // extends over their roots) split off at their roots (mitcad#1240).
      std::vector<TopoDS_Shape> left;
      const ShapeMap all = faces_of(trimmed);
      for (const int f : thin.thin) {
        if (taken_away.count(f) == 0) {
          for (const TopoDS_Shape& image : face_images(steps, body.face(f), all)) {
            left.push_back(image);
          }
        }
      }
      TopoDS_Compound seams;
      const std::vector<TopoDS_Shape> split_off =
          parts_at_roots(trimmed, left, images_in(trimmed, steps, removed), thickness, seams);
      laps.mark("the thin parts' roots looked for");
      shell_trace("cavity: the offset failed; " + std::to_string(split_off.size()) +
                  " thin parts to split off at their roots");
      if (!split_off.empty() && cut_away(split_off, seams)) {
        cavity = cavity_of(trimmed, steps, Depths());
        laps.mark("the offset without the parts split off, whole");
      }
    }
    if (cavity.IsNull()) {
      // Without the convex roundings tighter than the wall; where they
      // cannot go alone, the curved faces beside them go too.
      std::vector<TopoDS_Shape> taken;
      const ShapeMap removed_images = images_in(trimmed, steps, removed);
      for (TopExp_Explorer it(trimmed, TopAbs_FACE); it.More(); it.Next()) {
        if (!removed_images.Contains(it.Current()) && tighter_than(TopoDS::Face(it.Current()), thickness)) {
          taken.push_back(it.Current());
        }
      }
      shell_trace("cavity: the offset failed; " + std::to_string(taken.size()) +
                  " convex roundings tighter than the wall to take away");
      for (int round = 0; round < 3 && !taken.empty() && cavity.IsNull(); ++round) {
        if (round > 0 && !grow(trimmed, taken, removed_images)) {
          break;
        }
        History history;
        const TopoDS_Shape plain = without_faces(trimmed, taken, history);
        laps.mark("the tight roundings taken away");
        if (plain.IsNull()) {
          shell_trace("cavity: " + std::to_string(taken.size()) + " roundings could not be taken away");
          continue;
        }
        // Roundings no wider than the wall, and the faces beside them,
        // taken away change the body by less than the wall times their
        // area (a rounding of radius r adds (1 - pi / 4) r^2 a length, its
        // area pi / 2 r that length). A body that differs by more is not
        // the body without them (mitcad#2968: acid-9's twisted tower with
        // its sides and the ball's corner patches taken away came back as
        // its bore, and the cavity of the bore hollowed nothing).
        double taken_area = 0.0;
        for (const TopoDS_Shape& face : taken) {
          taken_area += face_area(face);
        }
        const double allowed = thickness * taken_area + kTolerance;
        const double changed = volume_change(trimmed, plain, allowed);
        laps.mark("the body without the tight roundings measured");
        if (changed > allowed) {
          shell_trace("cavity: " + std::to_string(taken.size()) +
                      " faces taken away change the body by more than the wall times their area");
          continue;
        }
        std::vector<History> through = steps;
        through.push_back(history);
        // (mitcad#6327) Kept for the cavity with the cuts filled, before the
        // offset widens its tolerances.
        if (without != nullptr && round == 0 && steps.empty()) {
          if (std::all_of(taken.begin(), taken.end(), [&](const TopoDS_Shape& face) {
                return tight_everywhere(TopoDS::Face(face), thickness);
              })) {
            *without = without_roundings(body, removed, plain, history, taken);
          } else {
            shell_trace("cavity: a tight rounding is wider than the wall somewhere; the body without them is not "
                        "kept for filling the cuts");
          }
        }
        cavity = cavity_of(plain, through, Depths());
        laps.mark("the offset without the tight roundings, whole");
        if (cavity.IsNull()) {
          continue;
        }
        steps = through;
        trimmed = plain;
      }
      // The geometry kernel's offset intersects the offset of each face
      // with those of the faces beside it along an edge. Where four faces
      // or more meet at a vertex, the offsets of two that meet only there
      // can cross each other all the same, along an edge the body does not
      // have (a stepped body whose side runs on up into a tapered face
      // beside the step's top: the side's offset meets the offset of the
      // tapered face round the corner, mitcad#2952, GitHub #974), and every
      // offset above fails. A body of planar faces with sharp corners is
      // then offset with every face's offset intersected with every other
      // (the kernel's complete intersection, made for solids of planar
      // faces), which finds those edges. Last, so that what the offsets
      // above build stays as it was (a fin split off at its root leaves
      // the side it stood on one inside face).
      if (cavity.IsNull() && join == GeomAbs_Intersection && all_planar(trimmed)) {
        shell_trace("cavity: the offset failed; every planar face's offset intersected with every other");
        complete = true;
        cavity = cavity_of(trimmed, steps, Depths());
      }
      // (mitcad#4467) Where the offset still fails with sharp joins: a part
      // standing at a vertex where the moved surfaces of the faces meeting
      // there have no common point (a boss whose foot runs past the side of
      // the face it stands on: its underside there and that face, moved the
      // wall into the material, are parallel planes twice the wall apart),
      // so that a sharp inside of the wall has no corner to meet in. As at
      // an edge above, the part stays solid: taken away, the faces round its
      // foot extended over it, and the cavity built without it. Grown from a
      // face at the vertex, the smallest first, across the edges where it
      // turns away from its neighbours (standing_part); the part must change
      // the body by no more than the wall times its area (take_away). Last,
      // after every other way above, so that a body any of them builds keeps
      // its walls as they were (a hexagonal cap on a flange thinner than the
      // wall is built by them with the cap hollow; taken first, the whole cap
      // stood solid on the flange).
      if (cavity.IsNull() && join == GeomAbs_Intersection) {
        const std::vector<UnmetSharpCorner> corners = unmet_sharp_corners(body, removed, thickness);
        bool stood = false;
        if (!corners.empty()) {
          const EdgeFaces edge_faces(body);
          // The part grown from each face, grown once; the parts tried.
          std::map<int, std::vector<int>> grown;
          std::set<std::vector<int>> tried;
          for (const UnmetSharpCorner& corner : corners) {
            if (std::any_of(corner.faces.begin(), corner.faces.end(),
                            [&](int f) { return taken_away.count(f) > 0; })) {
              continue;
            }
            std::vector<std::pair<double, int>> by_area;
            for (const int f : corner.faces) {
              by_area.emplace_back(face_area(body.face(f)), f);
            }
            std::sort(by_area.begin(), by_area.end());
            std::vector<int> seeds;
            for (const std::pair<double, int>& face : by_area) {
              seeds.push_back(face.second);
            }
            shell_trace("cavity: the moved surfaces of " + named(seeds) +
                        " have no common point at their corner; the part standing there left solid");
            for (const int seed : seeds) {
              auto known = grown.find(seed);
              if (known == grown.end()) {
                known = grown.emplace(seed, standing_part(body, seed, removed, edge_faces)).first;
              }
              std::vector<int> part = known->second;
              if (part.empty()) {
                continue;
              }
              std::sort(part.begin(), part.end());
              if (std::any_of(part.begin(), part.end(), [&](int f) { return taken_away.count(f) > 0; }) ||
                  !tried.insert(part).second) {
                continue;
              }
              if (take_away(part)) {
                stood = true;
                break;
              }
            }
          }
        }
        if (stood) {
          // The body's own offset, as first tried, without the part.
          complete = false;
          cavity = cavity_of(trimmed, steps, Depths());
        }
      }
      laps.mark("every face's offset with every other, and the parts standing at corners");
      // (mitcad#7296) Where the offset still fails with sharp joins on an
      // open shell whose kept faces meet along sharp convex edges only: the
      // cavity as what lies on the inside of every moved face
      // (cavity_between_moved_faces says when a body needs it). After the
      // ways above, so that a body any of them builds keeps its walls as
      // they were; the ways below are for parts that stand along a concave
      // edge, which such a body has not.
      if (cavity.IsNull() && join == GeomAbs_Intersection && !removed.empty() && thin.under_removed.empty()) {
        TopoDS_Shape between;
        std::vector<History> to_inside;
        // (An error the kernel raises here, or a crash in it, is this way
        // failing, as in the offsets above.)
        const bool ran = kernel_offset_ran([&](const Message_ProgressRange&) {
          between = cavity_between_moved_faces(trimmed, thickness, images_in(trimmed, steps, removed), to_inside);
        });
        if (ran && !between.IsNull() && TopExp_Explorer(between, TopAbs_SOLID).More()) {
          cavity = between;
          between_moved = true;
          offsets = std::move(to_inside);
        }
        laps.mark("every moved face with every other");
      }
      // (mitcad#5269) Where the offset still fails with sharp joins and an
      // edge of the body, moved with the wall, runs backwards (turned_edges:
      // a pad 0.38 across standing on a ball's flat moved out past the pad's
      // outer corner, shelled 0.18: the corner, standing on the ball, moved
      // in by the wall lies past the moved flat), the inside of the wall has
      // no such edge, and the kernel's offset, which keeps every edge, makes
      // a face whose boundary crosses itself. The part standing there (grown
      // from a face along that edge, the smaller first, as at a corner above:
      // standing_part) is taken away, the cavity of the rest built, and the
      // part's own hollow built alone: the part's solid (the body less the
      // rest, closed by the faces of the rest it stood on, its foot) offset
      // the wall into its material with its foot moved out the wall and the
      // margin, so that its hollow reaches into the rest's (the pad's: a
      // column 0.02 across from the moved flat less the wall up to its top
      // less the wall). The two are joined once the wall is checked below,
      // where what the part's hollow adds must keep the wall from every kept
      // face. Where the rest's offset or the part's fails, the step is undone:
      // the part is not left solid here.
      if (cavity.IsNull() && join == GeomAbs_Intersection) {
        const std::vector<std::pair<int, int>> turned = turned_edges(body, removed, thickness);
        const EdgeFaces edge_faces(body);
        std::set<std::vector<int>> tried;
        for (const auto& [first, second] : turned) {
          if (!cavity.IsNull()) {
            break;
          }
          std::vector<int> seeds{first, second};
          if (face_area(body.face(second)) < face_area(body.face(first))) {
            std::swap(seeds[0], seeds[1]);
          }
          shell_trace("cavity: the edge between " + named(seeds) +
                      " runs backwards moved with the wall; the part there hollowed alone");
          for (const int seed : seeds) {
            std::vector<int> part = standing_part(body, seed, removed, edge_faces);
            if (part.empty()) {
              continue;
            }
            std::sort(part.begin(), part.end());
            if (std::any_of(part.begin(), part.end(), [&](int f) { return taken_away.count(f) > 0; }) ||
                !tried.insert(part).second) {
              continue;
            }
            const TopoDS_Shape trimmed_before = trimmed;
            const std::vector<History> steps_before = steps;
            const std::set<int> taken_before = taken_away;
            const std::set<std::string> left_before = cavity_stop_now.left_solid;
            const auto undo = [&] {
              trimmed = trimmed_before;
              steps = steps_before;
              taken_away = taken_before;
              cavity_stop_now.left_solid = left_before;
            };
            if (!take_away(part)) {
              undo();
              continue;
            }
            complete = false;
            const TopoDS_Shape rest = cavity_of(trimmed, steps, Depths());
            if (rest.IsNull()) {
              shell_trace("cavity: the offset of the rest without the part " + named(part) + " failed");
              undo();
              continue;
            }
            // The part's solid, its foot the faces on the rest.
            BRepAlgoAPI_Cut less;
            NCollection_List<TopoDS_Shape> wholes;
            wholes.Append(trimmed_before);
            NCollection_List<TopoDS_Shape> rests;
            rests.Append(trimmed);
            less.SetArguments(wholes);
            less.SetTools(rests);
            less.SetNonDestructive(true);
            build(less);
            if (!less.IsDone() || less.HasErrors() || !TopExp_Explorer(less.Shape(), TopAbs_SOLID).More()) {
              shell_trace("cavity: the part " + named(part) + " could not be cut out of the body");
              undo();
              continue;
            }
            const TopoDS_Shape part_solid = less.Shape();
            ShapeMap foot;
            BRepClass3d_SolidClassifier on_rest(trimmed);
            for (TopExp_Explorer f(part_solid, TopAbs_FACE); f.More(); f.Next()) {
              const std::vector<Sample> points = samples(TopoDS::Face(f.Current()));
              if (points.empty()) {
                continue;
              }
              on_rest.Perform(points.front().point, 10 * kTolerance);
              if (on_rest.State() == TopAbs_ON) {
                foot.Add(f.Current());
              }
            }
            std::vector<History> own_offsets;
            const TopoDS_Shape part_cavity =
                foot.IsEmpty() ? TopoDS_Shape()
                               : offset_inside(part_solid, thickness, join, foot, thickness + margin, ShapeMap(),
                                               thickness, Depths(), false, own_offsets);
            if (part_cavity.IsNull()) {
              shell_trace("cavity: the part " + named(part) + " (" + std::to_string(foot.Extent()) +
                          " faces of its foot) could not be hollowed alone");
              undo();
              continue;
            }
            std::vector<History> to_part = steps_before;
            to_part.push_back(less.History());
            part_hollows.push_back(PartHollow{part_cavity, part_solid, to_part, own_offsets});
            // Hollowed, not left solid.
            cavity_stop_now.left_solid = left_before;
            shell_trace("cavity: the part " + named(part) + " hollowed alone");
            cavity = rest;
            break;
          }
        }
      }
      // (mitcad#5367) Where the offset still fails: a kept face narrower than
      // the wall that meets another kept face along a concave edge (the step
      // a plate leaves round the foot of a loft standing on it, 1.5 wide
      // under a 2 mm wall, the plate's sides 1.5 high beside it). The
      // Rounded wall rounds that edge with a tube as wide as the wall, which
      // reaches past the narrow face's far edge; with either join the
      // offsets of the plate's sides come to lie past the offset of the
      // loft's side: those faces' offsets vanish, and the offset, which
      // keeps every face, does not close up. The part the narrow face
      // belongs to (grown from it as the thin parts are, thin_parts: the
      // step and the plate's sides) stays solid: taken away, the faces round
      // it extended over it (the loft's side down to the plate's bottom),
      // and the cavity of the rest built, so that the wall is at least the
      // given thickness everywhere and thicker at the part, as the user
      // guide says of parts no thicker than the wall. Where the cavity of
      // the rest fails too, the step is undone. Last, after every other way
      // above, so that a body any of them builds keeps its walls as they
      // were.
      laps.mark("the parts at edges that run backwards");
      if (cavity.IsNull()) {
        std::set<int> vanishing;
        for (const int f : narrow_beside_concave_edges(body, removed, thickness)) {
          if (taken_away.count(f) == 0) {
            vanishing.insert(f);
          }
        }
        if (!vanishing.empty()) {
          shell_trace("cavity: the offset failed; narrower than the wall beside a concave edge: " +
                      named(vanishing) + "; the parts there left solid");
          // The parts of the faces `seeds` left solid and the cavity of the
          // rest built, on the copy `from` of the body where given; undone
          // where it fails or `keeps` refuses it.
          const auto leave_solid = [&](const std::set<int>& seeds, const std::function<bool()>& keeps,
                                       const BodyCopy* from) {
            const TopoDS_Shape trimmed_before = trimmed;
            const std::vector<History> steps_before = steps;
            const std::set<int> taken_before = taken_away;
            const std::set<std::string> left_before = cavity_stop_now.left_solid;
            if (from != nullptr) {
              steps.push_back(from->history);
              trimmed = from->shape;
            }
            bool any = false;
            for (const std::vector<int>& part : thin_parts(body, seeds, removed, thickness)) {
              if (std::any_of(part.begin(), part.end(), [&](int f) { return taken_away.count(f) > 0; })) {
                continue;
              }
              any = take_away(part) || any;
            }
            laps.mark("the parts narrower than the wall taken away");
            if (any) {
              complete = false;
              cavity = cavity_of(trimmed, steps, Depths());
              laps.mark("the offset without the narrow parts, whole");
              if (!cavity.IsNull() && !keeps()) {
                cavity = TopoDS_Shape();
              }
            }
            if (cavity.IsNull()) {
              if (any) {
                shell_trace("cavity: the offset failed with those parts left solid too; they are not");
              }
              trimmed = trimmed_before;
              steps = steps_before;
              taken_away = taken_before;
              cavity_stop_now.left_solid = left_before;
            }
          };
          // (mitcad#6807) With sharp joins, first only the faces the inside
          // of the wall runs past whole (passed_by_sharp_wall: a sliver of a
          // loft's end beside the ball standing on it), where the others
          // keep an inside of their own: a plate's side as high as the wall,
          // with the plate's bottom removed and a loft leaning out over it,
          // has its inside run on down through the opening and up into the
          // corner with the loft's. Left solid with the slivers, those sides
          // were gone from the body the cavity was built on, and the loft's
          // inside, extended down to the opening, came 1.08 from them under
          // a 2 mm wall. The cavity must keep the wall from the faces not
          // left solid here; else all of them are, as before. Built on the
          // body as it was before any offset: the slivers' corners, met again
          // by the faces extended over them, are then where the body has
          // them, not anywhere within the tolerances the failed offsets
          // widened. The bodies of the way after this one are not made from
          // these, so that the question whether Rounded builds the wall finds
          // them all (CavityMemory).
          if (join == GeomAbs_Intersection) {
            const std::vector<int> passed =
                passed_by_sharp_wall(body, removed, std::vector<int>(vanishing.begin(), vanishing.end()), thickness);
            if (!passed.empty() && passed.size() < vanishing.size()) {
              shell_trace("cavity: the inside of the wall runs past the whole of " + named(passed) +
                          " only; the parts there alone left solid first");
              leave_solid(std::set<int>(passed.begin(), passed.end()), [&] {
                const TopoDS_Compound inner = face_compound(cavity);
                DistanceTo to_inner(inner);
                for (const int f : vanishing) {
                  if (taken_away.count(f) > 0) {
                    continue;
                  }
                  double distance = std::numeric_limits<double>::infinity();
                  const bool measured = kernel_measured("the wall beside " + primary_name(body, f), [&] {
                    distance = nearest_faces(body.face(f), inner, to_inner).first;
                  });
                  if (!measured || !std::isfinite(distance) || wall_thinner(distance, thickness)) {
                    shell_trace("cavity: that cavity comes " + std::to_string(distance) + " from " +
                                primary_name(body, f) + ", nearer than the wall; all the narrow parts left solid");
                    return false;
                  }
                }
                return true;
              }, untouched && untouched->of.IsSame(trimmed) ? &*untouched : nullptr);
              laps.mark("the way of the faces the wall runs past, whole");
            }
          }
          if (cavity.IsNull()) {
            leave_solid(vanishing, [] { return true; }, nullptr);
          }
        }
      }
      if (cavity.IsNull()) {
        shell_trace("cavity: no inward offset could be built");
        return nullptr;
      }
    }
    laps.mark("the rest of the ways to an offset");

    // The wall at least as thick as given from the faces the inside of the
    // wall runs past (mitcad#1237): where the cavity comes nearer to one,
    // the faces of the trimmed body the nearest part of the cavity is offset
    // from go deeper by the difference, a few rounds while it helps.
    {
      std::vector<TopoDS_Shape> left_out;
      const ShapeMap kept = faces_of(trimmed);
      for (int f = 0; f < body.face_count(); ++f) {
        if (removed.count(f) == 0 && face_images(steps, body.face(f), kept).empty()) {
          left_out.push_back(body.face(f));
        }
      }
      if (cuts != nullptr) {
        left_out.insert(left_out.end(), cuts->taken.begin(), cuts->taken.end());
      }
      Depths extra;
      for (int round = 0; round < 4 && !left_out.empty(); ++round) {
        // The face of the trimmed body each face of the cavity comes from.
        NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher> source;
        for (int i = 1; i <= kept.Extent(); ++i) {
          for (const History& offset : offsets) {
            for (const TopoDS_Shape& made : offset->Generated(kept(i))) {
              source.Bind(made, kept(i));
            }
            for (const TopoDS_Shape& made : offset->Modified(kept(i))) {
              source.Bind(made, kept(i));
            }
          }
        }
        const TopoDS_Compound inner = face_compound(cavity);
        DistanceTo to_inner(inner);
        Depths more;
        for (const TopoDS_Shape& face_left : left_out) {
          const auto [distance, nearest] = nearest_faces(face_left, inner, to_inner);
          if (!(distance < thickness - kTolerance)) {
            continue;
          }
          for (const TopoDS_Shape& face : nearest) {
            const TopoDS_Shape* from_face = source.Seek(face);
            if (from_face == nullptr) {
              continue;
            }
            const double need = thickness - distance + 10 * kTolerance;
            double* already = more.ChangeSeek(*from_face);
            if (already == nullptr) {
              more.Bind(*from_face, need);
            } else {
              *already = std::max(*already, need);
            }
          }
        }
        if (more.IsEmpty()) {
          break;
        }
        Depths deeper = extra;
        for (Depths::Iterator it(more); it.More(); it.Next()) {
          double* already = deeper.ChangeSeek(it.Key());
          if (already == nullptr) {
            deeper.Bind(it.Key(), it.Value());
          } else {
            *already += it.Value();
          }
        }
        std::vector<History> tried;
        std::swap(tried, offsets);
        const TopoDS_Shape thicker = cavity_of(trimmed, steps, deeper);
        if (thicker.IsNull()) {
          std::swap(tried, offsets);
          break;
        }
        cavity = thicker;
        extra = deeper;
      }
    }

    laps.mark("the cavity deepened where it comes too near a face");

    // (mitcad#5269) The hollows of the parts built alone joined to the
    // cavity. What each adds to it (its hollow less the cavity) must keep
    // the wall from every kept face of the body, to a thousandth of the wall:
    // else the cavity is not built.
    if (!part_hollows.empty()) {
      TopoDS_Compound kept_faces;
      BRep_Builder kept_builder;
      kept_builder.MakeCompound(kept_faces);
      for (int f = 0; f < body.face_count(); ++f) {
        if (removed.count(f) == 0) {
          kept_builder.Add(kept_faces, body.face(f));
        }
      }
      DistanceTo to_kept(kept_faces);
      for (std::size_t i = 0; i < part_hollows.size(); ++i) {
        const PartHollow& part_hollow = part_hollows[i];
        BRepAlgoAPI_Cut added;
        NCollection_List<TopoDS_Shape> hollows;
        hollows.Append(part_hollow.hollow);
        NCollection_List<TopoDS_Shape> cavities;
        cavities.Append(cavity);
        added.SetArguments(hollows);
        added.SetTools(cavities);
        added.SetNonDestructive(true);
        build(added);
        if (!added.IsDone() || added.HasErrors()) {
          shell_trace("cavity: what a part's own hollow adds to the cavity could not be found");
          return nullptr;
        }
        if (TopExp_Explorer(added.Shape(), TopAbs_FACE).More()) {
          const BRepExtrema_DistShapeShape& apart = to_kept.measure(face_compound(added.Shape()));
          if (!apart.IsDone() || apart.NbSolution() == 0 || apart.Value() < thickness * (1.0 - 1.0e-3)) {
            shell_trace("cavity: a part's own hollow comes " +
                        (apart.IsDone() && apart.NbSolution() > 0 ? std::to_string(apart.Value()) : std::string("?")) +
                        " from a kept face, nearer than the wall");
            return nullptr;
          }
        }
        BRepAlgoAPI_Fuse joined;
        NCollection_List<TopoDS_Shape> arguments;
        arguments.Append(cavity);
        NCollection_List<TopoDS_Shape> tools;
        tools.Append(part_hollow.hollow);
        joined.SetArguments(arguments);
        joined.SetTools(tools);
        joined.SetNonDestructive(true);
        build(joined);
        if (!joined.IsDone() || joined.HasErrors() || !TopExp_Explorer(joined.Shape(), TopAbs_SOLID).More() ||
            !is_valid(joined.Shape())) {
          shell_trace("cavity: a part's own hollow could not be joined to the cavity");
          return nullptr;
        }
        // Every history so far carried on to the joined cavity's faces.
        const History through = joined.History();
        for (const History& offset : offsets) {
          offset->Merge(through);
        }
        for (std::size_t j = 0; j <= i; ++j) {
          for (const History& offset : part_hollows[j].offsets) {
            offset->Merge(through);
          }
        }
        cavity = joined.Shape();
        shell_trace("cavity: a part's own hollow joined to the cavity");
      }
    }

    // The cavity's faces named after the body's faces they come from.
    FaceNamer cavity_names(cavity);
    const ShapeMap trimmed_faces = faces_of(trimmed);
    for (int f = 0; f < body.face_count(); ++f) {
      const NameList& names = body.face_names(f);
      if (removed.count(f) > 0 || names.empty()) {
        continue;
      }
      for (const TopoDS_Shape& image : face_images(steps, body.face(f), trimmed_faces)) {
        for (const History& offset : offsets) {
          std::vector<TopoDS_Shape> made;
          for (const TopoDS_Shape& s : offset->Generated(image)) {
            made.push_back(s);
          }
          for (const TopoDS_Shape& s : offset->Modified(image)) {
            made.push_back(s);
          }
          for (const TopoDS_Shape& face : made) {
            if (face.ShapeType() != TopAbs_FACE) {
              continue;
            }
            for (const std::string& name : names) {
              cavity_names.add(face, face_name(feature, "offset", name));
            }
          }
        }
      }
    }
    // (mitcad#5269) The faces of the parts' own hollows named the same way,
    // through the part's solid and its offset.
    for (const PartHollow& part_hollow : part_hollows) {
      const ShapeMap part_faces = faces_of(part_hollow.part);
      for (int f = 0; f < body.face_count(); ++f) {
        const NameList& names = body.face_names(f);
        if (removed.count(f) > 0 || names.empty()) {
          continue;
        }
        for (const TopoDS_Shape& image : face_images(part_hollow.steps, body.face(f), part_faces)) {
          for (const History& offset : part_hollow.offsets) {
            std::vector<TopoDS_Shape> made;
            for (const TopoDS_Shape& s : offset->Generated(image)) {
              made.push_back(s);
            }
            for (const TopoDS_Shape& s : offset->Modified(image)) {
              made.push_back(s);
            }
            for (const TopoDS_Shape& face : made) {
              if (face.ShapeType() != TopAbs_FACE || cavity_names.named(face)) {
                continue;
              }
              for (const std::string& name : names) {
                cavity_names.add(face, face_name(feature, "offset", name));
              }
            }
          }
        }
      }
    }
    // The faces made from the body's edges and vertices (rounded joins, and
    // the ends of the wall at removed faces) when they have no name yet.
    const auto name_made = [&](const TopoDS_Shape& source, TopAbs_ShapeEnum kind, const std::string& name) {
      for (const TopoDS_Shape& image : follow(steps, source)) {
        if (image.ShapeType() != kind) {
          continue;
        }
        for (const History& offset : offsets) {
          for (const TopoDS_Shape& face : offset->Generated(image)) {
            if (face.ShapeType() == TopAbs_FACE && !cavity_names.named(face)) {
              cavity_names.add(face, name);
            }
          }
        }
      }
    };
    for (int e = 0; e < body.edge_count(); ++e) {
      if (body.edge_name(e).empty()) {
        continue;
      }
      bool at_removed = false;
      for (int f : faces_at_edge(body, e)) {
        at_removed = at_removed || removed.count(f) > 0;
      }
      name_made(body.edge(e), TopAbs_EDGE,
                face_name(feature, at_removed ? "offset_cap" : "offset", body.edge_name(e)));
    }
    for (int v = 0; v < body.vertex_count(); ++v) {
      if (!body.vertex_name(v).empty()) {
        name_made(body.vertex(v), TopAbs_VERTEX, face_name(feature, "offset", body.vertex_name(v)));
      }
    }
    ShapePtr named_cavity = cavity_names.shape();
    if (cuts != nullptr && cuts->grown) {
      // The cavity of the body with its cuts filled less the cuts grown by
      // the wall (mitcad#2968).
      named_cavity = less_grown(*named_cavity, *cuts->grown);
      if (!named_cavity) {
        shell_trace("cavity: the cuts grown by the wall could not be cut out of the cavity");
        return nullptr;
      }
      cavity = named_cavity->occt();
    }
    if (cuts != nullptr) {
      // The cavity of the body without its faces on balls it lies in, kept
      // inside those balls shrunk by the wall (mitcad#4426).
      for (const ShapePtr& ball : cuts->within) {
        named_cavity = kept_within(*named_cavity, *ball);
        if (!named_cavity) {
          shell_trace("cavity: the cavity could not be kept inside the ball shrunk by the wall");
          return nullptr;
        }
      }
      cavity = named_cavity->occt();
    }

    laps.mark("the cavity's names, the cuts and balls taken out of it");
    // `from` less the cavity.
    BRepAlgoAPI_Cut cut;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(from.occt());
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(cavity);
    cut.SetArguments(arguments);
    cut.SetTools(tools);
    cut.SetNonDestructive(true);
    // (Its few faces are large and dense where the kernel's offset failed on
    // a loft: 20 s one pair after the other, mitcad#7296.)
    cut.SetRunParallel(between_moved);
    build(cut);
    if (!cut.IsDone() || cut.HasErrors()) {
      shell_trace("cavity: the cavity could not be cut out of the body");
      return nullptr;
    }
    laps.mark("the cavity cut out of the body");
    const TopoDS_Shape hollowed = cut.Shape();
    const History history = cut.History();
    FaceNamer namer(hollowed);
    // The removed faces of `from` are the body's own when it is the body.
    std::vector<int> except;
    if (&from == &own) {
      except.assign(own_removed.begin(), own_removed.end());
    }
    // The cavity keeps the wall's thickness from the kept faces: one that
    // cuts into a kept face is wrong (the kernel's offset dropped faces it
    // should have kept).
    // (mitcad#6268) From here on the hollowed body is checked: an error the
    // kernel raises in a check refuses it, and the shell's refusal names the
    // check (CavityStop::checking, set while one runs).
    cavity_stop_now.checking = kKeptFacesUnchecked;
    if (refusal_asked("shell wall check") || refusal_asked("shell offset and wall check")) {
      throw Standard_Failure("");
    }
    const ShapeMap hollowed_faces = faces_of(hollowed);
    for (int f = 0; f < from.face_count(); ++f) {
      if (std::find(except.begin(), except.end(), f) != except.end()) {
        continue;
      }
      double area = 0.0;
      for (const TopoDS_Shape& image : face_images({history}, from.face(f), hollowed_faces)) {
        area += spanned_area_of(image);
      }
      const double before = spanned_area_of(from.face(f));
      if (area < before - 1.0e-6 * std::max(1.0, before)) {
        shell_trace("cavity: it cuts into kept face " + primary_name(from, f) + " (area " + std::to_string(area) +
                    " of " + std::to_string(before) + " left)");
        cavity_stop_now.checking = nullptr;
        return nullptr;
      }
    }
    cavity_stop_now.checking = nullptr;
    namer.carry(*history, from, except);
    namer.carry(*history, *named_cavity);
    for (int f : except) {
      const std::string name = primary_name(own, f);
      if (name.empty()) {
        continue;
      }
      for (const TopoDS_Shape& image : face_images({history}, own.face(f), faces_of(hollowed))) {
        namer.add(image, face_name(feature, "offset_cap", name));
      }
    }
    namer.finish();
    ShapePtr result = namer.shape();

    // (mitcad#4982) Whether the cut took the cavity out: `from` less the
    // cavity holds no point inside the cavity. Points a quarter of the wall
    // (or, where the cavity is thinner, a fiftieth) under each face of the
    // cavity, a few per face, classified against the cavity and then the
    // result. Classified, not measured: in some runs the Rounded shell of a
    // half torus with two bosses came back with the cavity left in, voids
    // of no volume and the body's volume (the geometry kernel's maps are
    // keyed by the shapes' addresses, so its steps can differ from run to
    // run), and neither a volume nor the check below that the body is not
    // solid where the void belongs saw it: that check's grid over the
    // body's box has no point in a tube 16 across whose ring is 60 across.
    // A result holding most of those points has the cavity left in: the
    // cut is wrong, and the next cavity step is tried. A closed shell whose
    // cavity has no such point at all hollowed nothing.
    laps.mark("the kept faces measured and the result named");
    cavity_stop_now.checking = kHollowUnchecked;
    int inside_cavity = 0;
    int left_in = 0;
    {
      Inside in_cavity(cavity);
      Inside in_hollowed(hollowed);
      for (TopExp_Explorer it(cavity, TopAbs_FACE); it.More(); it.Next()) {
        throw_if_cancelled();
        int taken = 0;
        for (const Sample& sample : samples(TopoDS::Face(it.Current()), 3)) {
          if (taken == 2) {
            break;
          }
          for (const double depth : {margin, 0.02 * thickness}) {
            const gp_Pnt point = sample.point.Translated(gp_Vec(sample.normal) * -depth);
            if (!in_cavity.holds(point)) {
              continue;
            }
            ++taken;
            ++inside_cavity;
            if (in_hollowed.holds(point)) {
              ++left_in;
            }
            break;
          }
        }
      }
    }
    if (shell_tracing()) {
      shell_trace("cavity: " + std::to_string(left_in) + " of " + std::to_string(inside_cavity) +
                  " points inside the cavity are inside the result");
    }
    if (inside_cavity > 0 && 2 * left_in > inside_cavity) {
      shell_trace("cavity: the cut left the cavity in");
      cavity_stop_now.checking = nullptr;
      return nullptr;
    }

    // Whether the cut took anything out of `from`. (mitcad#4982) The volume
    // with a fixed number of points per face alone is not enough: the same
    // body with some of its faces split by a cut can come out more than a
    // millionth of a mm3 smaller, so a cut that hollowed nothing passed as a
    // shell (the Rounded shell of a half torus with two bosses came back as
    // the body itself, one shell of its volume, in some runs: the geometry
    // kernel's maps are keyed by the shapes' addresses, so its offset can
    // differ from run to run).
    //  - A closed shell (no face removed): the cavity lies the wall or more
    //    inside every face of the body it was built on, whose faces lie on
    //    or inside the body's (thin parts taken away, cuts filled, balls),
    //    so a cut that hollowed something encloses a void, a shell more
    //    than `from` has. Counted, not measured: the adaptive measure is off
    //    by a different amount on a face the cut changes (mitcad#4394), and
    //    the check by the adaptive volumes alone still let such a result
    //    through in a later run. The check below that the body is not solid
    //    where the void belongs counts only faces whose inside of the wall
    //    is in the result, so it does not catch it either.
    //  - An open shell (its cavity opens through the removed faces) encloses
    //    none: where the result has no more shells than `from`, the adaptive
    //    volumes must agree that the cut took something out, by more than a
    //    millionth of the body, ten times what the integration asked to
    //    1e-7 can be off by on each.
    const auto shells = [](const TopoDS_Shape& shape) {
      int count = 0;
      for (TopExp_Explorer it(shape, TopAbs_SHELL); it.More(); it.Next()) {
        ++count;
      }
      return count;
    };
    bool hollowed_any = solid_volume(from.occt()) - solid_volume(hollowed) > kTolerance;
    const bool closed = removed.empty() && own_removed.empty();
    if (hollowed_any && closed && shells(hollowed) <= shells(from.occt())) {
      shell_trace("cavity: the cut encloses no void in a closed shell");
      hollowed_any = false;
    }
    if (hollowed_any && closed && inside_cavity == 0) {
      shell_trace("cavity: the cavity of a closed shell has no point inside it");
      hollowed_any = false;
    }
    if (hollowed_any && !closed) {
      if (shells(hollowed) <= shells(from.occt())) {
        const double before = precise_volume(from.occt());
        const double taken = before - precise_volume(hollowed);
        hollowed_any = taken > std::max(kTolerance, 1.0e-6 * std::abs(before));
        if (!hollowed_any) {
          char line[160];
          std::snprintf(line, sizeof line,
                        "cavity: the cut encloses no void and takes %.9f mm3 of %.6f out (adaptive volumes)", taken,
                        before);
          shell_trace(line);
        }
      }
    }
    if (!hollowed_any) {
      // (Where the body has a point further than the wall and the margin
      // from every kept face, the void belongs there: the cavity is wrong,
      // not the wall too thick for the body, mitcad#2968; the cavity with the
      // cuts along cylinders filled is tried next, mitcad#4370.)
      const auto asked = std::chrono::steady_clock::now();
      const bool thick = solid_where_void_belongs(feature, own, own_removed, thickness, join, *result, true);
      if (shell_tracing()) {
        const auto ms =
            std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now() - asked).count();
        shell_trace("cavity: it hollowed nothing; the body " + std::string(thick ? "has" : "has no") +
                    " point further than the wall from every kept face (judged in " + std::to_string(ms) +
                    " ms)");
      }
      cavity_stop_now.checking = nullptr;
      if (thick) {
        return nullptr;
      }
      std::vector<std::string> names;
      for (int f = 0; f < own.face_count(); ++f) {
        if (own_removed.count(f) == 0 && !primary_name(own, f).empty()) {
          names.push_back(primary_name(own, f));
        }
      }
      std::sort(names.begin(), names.end());
      throw std::runtime_error(placed_error(
          "shell failed; the wall does not fit under " + faces_counted(names) + ": nothing can be hollowed",
          "shell failed; the wall does not fit under " + faces_phrase(names) + ": nothing can be hollowed",
          face_places(names)));
    }
    // A cavity that leaves the body solid where the void belongs is no
    // shell (mitcad#2968): the kernel's failure stands.
    laps.mark("points inside the cavity and the volumes checked");
    const bool solid = solid_where_void_belongs(feature, own, own_removed, thickness, join, *result);
    laps.mark("the void looked for where it belongs");
    cavity_stop_now.checking = nullptr;
    if (solid) {
      return nullptr;
    }
    note_missing_walls(feature, own, own_removed, thickness, *result);
    laps.mark("the missing walls noted");
    return result;
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& failure) {
    shell_trace(std::string("cavity: the geometry kernel raised ") + typeid(failure).name() + ": " +
                failure.what());
    if (cavity_stop_now.unchecked == nullptr) {
      cavity_stop_now.unchecked = cavity_stop_now.checking;
    }
    cavity_stop_now.checking = nullptr;
    return nullptr;
  }
}

// At most this many cuts are filled.
constexpr std::size_t kMostCuts = 64;

// The body with its thin parts taken away (a modelled thread's teeth), for
// filling its cuts along cylinders (mitcad#2968).
struct WithoutThinParts {
  // The body without them, its faces named as those they came from; null
  // where the body has none, or they cannot be taken away.
  ShapePtr shape;
  // The removed faces' indices in it.
  std::set<int> removed;
  // The indices in it (without it: in the body) of the faces of a thin part
  // and those beside one (sharing an edge with one: the bore a thread runs
  // along, the faces round its mouth): the cuts along them are not filled.
  // In it, a cut's wall that met a part only along a floor of its own cut
  // is not among them (mitcad#4820).
  std::set<int> beside;
};

// The faces in `floors` (the flat floors at the ends of the cuts along
// cylinders that are to be filled) start no thin part (mitcad#4441): a floor
// is thin where the material between it and the face beyond is thinner than
// twice the wall (a cross bore's end 4 mm from the body's side under a
// 2.4 mm wall), but it goes with its cut when the cut is filled, and the
// cut's cylinder grown by the wall keeps the wall there. Before, such a
// floor made its bore a cut beside a thin part, left unfilled, and the
// body's own cavity was all that was left.
//
// The same for the walls of a cut (mitcad#4422) where no face beside them
// (sharing an edge with them, other than the cut's own) is thin: a hole
// nearer than twice the wall to the body's side (a pattern's holes 1.2 to
// 1.6 mm from a spline outline under a 1.6 mm wall) has thin walls, but it
// goes with its cut too, and the cut's cylinder grown by the wall keeps the
// wall round it. Before, each such hole was taken away as a thin part
// (filled) and its cut, beside a thin part, left unfilled; of three such
// holes the third could not be taken away, whichever it was, and the
// inward offset of the body was then invalid or empty. The bore a modelled
// thread runs along stays as it was: the teeth beside it are thin.
WithoutThinParts without_thin_parts(const Shape& body, const std::set<int>& removed, double thickness,
                                    const std::vector<CylinderCut>& cuts) {
  WithoutThinParts out;
  Thinness thin = thinness(body, removed, thickness);
  const EdgeFaces edge_faces(body);
  for (const CylinderCut& cut : cuts) {
    for (const int f : cut.floors) {
      if (thin.thin.erase(f) > 0) {
        shell_trace("cavity: the floor " + primary_name(body, f) +
                    " of a cut along a cylinder is thin; it goes with its cut, not as a thin part");
      }
    }
  }
  // (Each cut judged on the thin faces as found, then their walls taken out
  // of them: the order of the cuts does not matter.)
  std::vector<int> walls_going;
  for (const CylinderCut& cut : cuts) {
    std::set<int> own(cut.walls.begin(), cut.walls.end());
    own.insert(cut.floors.begin(), cut.floors.end());
    bool any_thin = false;
    bool thin_beside = false;
    for (const int w : cut.walls) {
      any_thin = any_thin || thin.thin.count(w) > 0;
      for (TopExp_Explorer e(body.face(w), TopAbs_EDGE); e.More() && !thin_beside; e.Next()) {
        const int edge = body.edge_index(e.Current());
        if (edge < 0) {
          continue;
        }
        for (const int g : edge_faces.at(edge)) {
          if (own.count(g) == 0 && thin.thin.count(g) > 0) {
            thin_beside = true;
            break;
          }
        }
      }
    }
    if (any_thin && !thin_beside) {
      walls_going.insert(walls_going.end(), cut.walls.begin(), cut.walls.end());
    }
  }
  for (const int w : walls_going) {
    if (thin.thin.erase(w) > 0) {
      shell_trace("cavity: the wall " + primary_name(body, w) +
                  " of a cut along a cylinder is thin; it goes with its cut, not as a thin part");
    }
  }
  std::set<int> part_faces;
  // (mitcad#4579) With the plates that go with them, as in cavity_shell_of.
  std::vector<std::vector<int>> parts = thin_parts(body, thin.thin, removed, thickness);
  std::vector<std::pair<std::pair<int, int>, std::size_t>> part_plates;
  plates_of_parts(body, thin.pairs, parts, thickness, part_plates);
  for (const std::vector<int>& part : parts) {
    part_faces.insert(part.begin(), part.end());
  }
  if (part_faces.empty()) {
    return out;
  }
  // (mitcad#4820) Each cut's walls with the cut's own floors: a wall that
  // meets a part only along a floor of its own cut (a hole running under a
  // boss's foot, the foot's piece over the hole closing it there) is not
  // beside the part once the part is taken away. The cut is then a plain
  // hole open at that end and is filled with the others. Before, such a
  // hole was left unfilled; it lay nearer the body's side than the wall, so
  // the inward offset of the body with the other cuts filled was invalid or
  // failed (a pattern's last hole under one of two cylinders 0.00001 mm
  // apart, on a ball's flat top, a cylinder's top and a half torus's flat
  // face). The bore a modelled thread runs along meets its teeth
  // themselves, not a floor, and stays beside them.
  std::map<int, std::set<int>> own_floors;
  for (const CylinderCut& cut : cuts) {
    for (const int w : cut.walls) {
      own_floors[w].insert(cut.floors.begin(), cut.floors.end());
    }
  }
  const auto own_floor = [&](int wall, int g) {
    const auto found = own_floors.find(wall);
    return found != own_floors.end() && found->second.count(g) > 0;
  };
  std::set<int> beside = part_faces;
  std::set<int> beside_taken = part_faces;
  for (int f = 0; f < body.face_count(); ++f) {
    for (TopExp_Explorer e(body.face(f), TopAbs_EDGE); e.More() && beside_taken.count(f) == 0; e.Next()) {
      const int edge = body.edge_index(e.Current());
      if (edge < 0) {
        continue;
      }
      for (const int g : edge_faces.at(edge)) {
        if (part_faces.count(g) > 0) {
          beside.insert(f);
          if (!own_floor(f, g)) {
            beside_taken.insert(f);
            break;
          }
        }
      }
    }
  }
  // (Where they cannot be taken away: the body's own, every face beside
  // them.)
  out.beside = beside;
  std::vector<TopoDS_Shape> faces;
  double area = 0.0;
  for (const int f : part_faces) {
    faces.push_back(body.face(f));
    area += face_area(body.face(f));
  }
  History history;
  const TopoDS_Shape plain = without_faces(body.occt(), faces, history);
  // As in cavity_shell_of: a part no thicker than twice the wall holds less
  // than the wall times the area of its faces (measured as there,
  // volume_change).
  if (plain.IsNull() ||
      volume_change(body.occt(), plain, thickness * area + kTolerance) > thickness * area + kTolerance) {
    shell_trace("cavity: the thin parts could not be taken away before filling the cuts along cylinders");
    return out;
  }
  const ShapeMap all = faces_of(plain);
  std::vector<Shape::NamedFace> named;
  std::vector<std::pair<TopoDS_Shape, bool>> marked;
  for (int f = 0; f < body.face_count(); ++f) {
    for (const TopoDS_Shape& image : face_images({history}, body.face(f), all)) {
      named.push_back({image, body.face_names(f)});
      if (removed.count(f) > 0 || beside_taken.count(f) > 0) {
        marked.emplace_back(image, removed.count(f) > 0);
      }
    }
  }
  ShapePtr shape = std::make_shared<Shape>(plain, named);
  std::set<int> removed_in;
  std::set<int> beside_in;
  for (const auto& [image, is_removed] : marked) {
    const int index = shape->face_index(image);
    if (index < 0) {
      if (is_removed) {
        return out;
      }
      continue;
    }
    (is_removed ? removed_in : beside_in).insert(index);
  }
  if (removed_in.size() < removed.size()) {
    return out;
  }
  out.shape = std::move(shape);
  out.removed = std::move(removed_in);
  out.beside = std::move(beside_in);
  for (const int f : part_faces) {
    cavity_stop_now.left_solid.insert(primary_name(body, f));
  }
  return out;
}

// The cavity with the body's cuts along cylinders filled (mitcad#2968): the
// body less B, where B is the inward offset of the body with its cuts filled
// less each cut's cylinder grown by the wall. The inside of a wall at least
// the wall's thickness from the faces of the filled body and from the cut's
// cylinder is at least that far from the body's own faces: the same wall,
// built without the geometry kernel's offset having to intersect the offset
// of a hole's wall with the offsets of faces it shares no edge with (a hole
// biting into a pad on the face beside it, a notch next to a corner, a bore
// passing near a face: their offsets cross away from any common edge).
// Only cuts the filled body less their cylinders gives back exactly (a
// cylinder running past the body where no floor closes it) are filled. Null
// where there are none, or the cavity cannot be built so either.
//
// This is the filling of `cuts`, cuts of `base` (the faces `base_removed`
// open): the body, or the body without the faces `taken` (faces of the body)
// or its thin parts.
ShapePtr cavity_less_cuts(const std::string& feature, const Shape& body, const std::set<int>& removed,
                          const Shape& base, const std::set<int>& base_removed, std::vector<CylinderCut> cuts,
                          const std::vector<TopoDS_Shape>& taken, double thickness, GeomAbs_JoinType join,
                          const Shape& from) {
  try {
    if (cuts.empty() || cuts.size() > kMostCuts) {
      return nullptr;
    }
    if (shell_tracing()) {
      // (mitcad#4422) Each cut as found: its cylinder, its extent along the
      // axis and whether a floor closes it there.
      for (const CylinderCut& cut : cuts) {
        shell_trace("cavity: a cut along a cylinder of radius " + std::to_string(cut.radius) + ", " +
                    std::to_string(cut.walls.size()) + " walls spanning " + std::to_string(cut.span) +
                    " rad, from " + std::to_string(cut.from) + (cut.floor_from ? " (floor)" : "") + " to " +
                    std::to_string(cut.to) + (cut.floor_to ? " (floor)" : "") + " along the axis");
      }
    }
    // (The body's volume sets only the tolerance; whether a cut fills
    // exactly is measured on the volumes where the shapes differ, which
    // are small near the cuts, mitcad#4370 and mitcad#4394.)
    const double volume = precise_volume(base.occt());
    const double tolerance = 1.0e-5 * std::max(1.0, volume);
    // (mitcad#4422) The fuzzy value of the check's second measure: a
    // millionth of the body's size (4e-6 mm for a body 4 mm across, 2.6e-3 mm
    // for one 2600 mm across).
    const double fuzzy = [&] {
      Bnd_Box box;
      BRepBndLib::Add(base.occt(), box);
      return box.IsVoid() ? 0.0 : kTolerance * std::sqrt(box.SquareExtent());
    }();
    const double past = 1.0 + 2.0 * thickness;
    // The cuts' cylinders (grown by `grow`), or null where one cannot be made.
    const auto cylinders = [&](const std::vector<CylinderCut>& chosen, double grow) {
      BRep_Builder builder;
      TopoDS_Compound all;
      builder.MakeCompound(all);
      for (const CylinderCut& cut : chosen) {
        const auto [low, high] = extent_along(base.occt(), cut.axis);
        const TopoDS_Shape cylinder = cut_cylinder(cut, low, high, past, grow, join);
        if (cylinder.IsNull()) {
          return TopoDS_Compound();
        }
        builder.Add(all, cylinder);
      }
      return all;
    };
    // Whether the filled body less the cuts' cylinders is the body: they cut
    // nothing of the body, and take from the filled body what the body has
    // not. Measured by the volumes where the shapes differ, not by the
    // bodies' whole volumes (mitcad#4394): on a body bounded by a spline,
    // the geometry kernel's volume of the whole body is far off, and by a
    // different amount where a boolean rebuilds a face the spline bounds,
    // as cutting a pattern's copy of a hole rebuilt the top face of a
    // plate (its cylinder, turned, does not share the hole's edges as the
    // first hole's does); the differences are bounded by the cuts' planes
    // and cylinders.
    const auto exact = [&](const Shape& filled, const std::vector<CylinderCut>& chosen) {
      const TopoDS_Compound tools = cylinders(chosen, 0.0);
      if (tools.IsNull()) {
        return false;
      }
      // The body inside the cylinders, the filled body outside them and the
      // body, and the body outside the filled body: none, where exact.
      BRep_Builder builder;
      TopoDS_Compound tools_and_body;
      builder.MakeCompound(tools_and_body);
      builder.Add(tools_and_body, tools);
      builder.Add(tools_and_body, base.occt());
      const auto none = [&](double v) { return v >= 0.0 && v < tolerance; };
      const auto measured = [&](double fuzz) {
        const double inside = volume_in(base.occt(), tools, fuzz);
        const double added = volume_less(filled.occt(), tools_and_body, fuzz);
        const double lost = volume_less(base.occt(), filled.occt(), fuzz);
        const bool same = none(inside) && none(added) && none(lost);
        if (!same && shell_tracing()) {
          // (mitcad#4370: which differs, and by how much; -1 is a boolean the
          // geometry kernel could not make.)
          char line[320];
          std::snprintf(line, sizeof line,
                        "cavity: the body inside the cylinders %.6f, the filled body outside them and the body "
                        "%.6f, the body outside the filled body %.6f mm3 (within %.6f; fuzzy value %g)",
                        inside, added, lost, tolerance, fuzz);
          shell_trace(line);
        }
        return same;
      };
      if (measured(0.0)) {
        return true;
      }
      shell_dump("cuts-cylinders", tools);
      shell_dump("cuts-filled", filled.occt());
      // (mitcad#4422) Measured again with the fuzzy value of the body's
      // size: the filled body's face on the spline side, rebuilt over the
      // slit, lies on the body's side within a few millionths of the body's
      // size, which at 1000 mm is more than the boolean's own tolerance; it
      // then took the two for different faces and kept the whole filled
      // body less the cylinders as "outside the body" (3.18e9 mm3 of a
      // body of 3.18e9, against a tolerance of 31845).
      return fuzzy > 0.0 && measured(fuzzy);
    };
    std::set<int> removed_in_filled;
    ShapePtr filled = filled_cuts(base, cuts, base_removed, removed_in_filled);
    if (!filled || !exact(*filled, cuts)) {
      // Each cut alone; those that fill exactly, together.
      std::vector<CylinderCut> fitting;
      for (const CylinderCut& cut : cuts) {
        std::set<int> alone_removed;
        const ShapePtr alone = filled_cuts(base, {cut}, base_removed, alone_removed);
        if (alone && exact(*alone, {cut})) {
          fitting.push_back(cut);
        } else if (shell_tracing()) {
          std::string walls;
          for (const int w : cut.walls) {
            walls += (walls.empty() ? "" : ", ") + primary_name(base, w);
          }
          shell_trace(std::string("cavity: the cut along [") + walls + "] " +
                      (alone ? "is not filled exactly" : "cannot be filled"));
        }
      }
      if (fitting.empty() || fitting.size() == cuts.size()) {
        shell_trace("cavity: no cut along a cylinder can be filled exactly");
        return nullptr;
      }
      cuts = fitting;
      filled = filled_cuts(base, cuts, base_removed, removed_in_filled);
      if (!filled || !exact(*filled, cuts)) {
        shell_trace("cavity: the cuts along cylinders cannot be filled together");
        return nullptr;
      }
    }
    shell_trace("cavity: " + std::to_string(cuts.size()) + " cuts along cylinders filled");
    shell_dump("cavity-filled", filled->occt());
    // The cuts' cylinders grown by the wall, their faces named as the inside
    // of the wall of the cut's faces (the floors' where they come from a
    // floor).
    std::vector<Shape::NamedFace> named;
    BRep_Builder builder;
    TopoDS_Compound grown;
    builder.MakeCompound(grown);
    for (const CylinderCut& cut : cuts) {
      const auto [low, high] = extent_along(base.occt(), cut.axis);
      const TopoDS_Shape cylinder = cut_cylinder(cut, low, high, past, thickness, join);
      if (cylinder.IsNull()) {
        return nullptr;
      }
      builder.Add(grown, cylinder);
      const auto names_of = [&](const std::vector<int>& faces) {
        NameList names;
        for (const int f : faces) {
          for (const std::string& name : base.face_names(f)) {
            const std::string inside = face_name(feature, "offset", name);
            if (std::find(names.begin(), names.end(), inside) == names.end()) {
              names.push_back(inside);
            }
          }
        }
        return names;
      };
      const NameList walls = names_of(cut.walls);
      const NameList floors = cut.floors.empty() ? walls : names_of(cut.floors);
      for (TopExp_Explorer it(cylinder, TopAbs_FACE); it.More(); it.Next()) {
        const bool wall = BRepAdaptor_Surface(TopoDS::Face(it.Current()), false).GetType() == GeomAbs_Cylinder;
        named.push_back({it.Current(), wall ? walls : floors});
      }
    }
    FilledCuts info;
    info.body = &body;
    info.removed = &removed;
    info.grown = std::make_shared<Shape>(grown, named);
    info.taken = taken;
    return cavity_shell_of(feature, *filled, removed_in_filled, thickness, join, from, &info);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& failure) {
    shell_trace(std::string("cavity: the geometry kernel raised ") + typeid(failure).name() + ": " +
                failure.what() + " filling the cuts along cylinders");
    return nullptr;
  }
}

// cavity_less_cuts of the body's cuts along cylinders, the body's thin parts
// taken away first. Where the cavity of the body as it is took the body's
// roundings no wider than the wall away (`without`) and the body has no thin
// parts, the cuts are first filled on that body (mitcad#6327): the kernel's
// offset has failed on those roundings in this shell already, the inside of
// the wall is the same without them, and taking them away again from the
// filled body took as long as the first time (12 of the 73 s of a twisted
// tower's shell, and the offset that fails on them 7 s more). Where that
// builds nothing valid, the cuts are filled on the body with its roundings
// as before.
ShapePtr shell_by_filled_cuts(const std::string& feature, const Shape& body, const std::set<int>& removed,
                              double thickness, GeomAbs_JoinType join, const Shape& from,
                              const WithoutRoundings& without) {
  try {
    // The thin parts (a modelled thread's teeth) are taken away before the
    // cuts are filled, and the cuts are filled on the body without them
    // (mitcad#2968): the cavity takes them away anyway, and filling a cut
    // beside them rebuilds a face they meet (the top face round a thread's
    // mouth), which the geometry kernel could not do for half of the holes
    // round a threaded hole (they stayed unfilled and the offset failed at
    // the holes biting into pads). The cuts of a thin part and those beside
    // one (the bore a thread runs along) are not filled: filling them with
    // the thread there was not finished within the time limit, and the
    // cavity's wall runs round them as it is.
    //
    // (Rounded joins round the rim of a floor by a torus, cut_cylinder; a
    // wall as wide as the cut's radius or wider too, mitcad#4517: before,
    // such cuts were not filled, and the holes of a pattern narrower than
    // the wall, whose walls cross, were left to offsets that fail.)
    const auto fillable = [&](const Shape& shape, const std::set<int>& shape_removed) {
      return cylinder_cuts(shape, shape_removed);
    };
    // The floors of the body's cuts, and their walls with no thin face
    // beside them, go with their cuts (mitcad#4441, mitcad#4422).
    const WithoutThinParts plain = without_thin_parts(body, removed, thickness, fillable(body, removed));
    const Shape& base = plain.shape ? *plain.shape : body;
    const std::set<int>& base_removed = plain.shape ? plain.removed : removed;
    if (plain.shape) {
      shell_trace("cavity: the thin parts taken away before filling the cuts along cylinders");
    }
    std::vector<CylinderCut> cuts = fillable(base, base_removed);
    if (!plain.beside.empty()) {
      const std::size_t before = cuts.size();
      cuts.erase(std::remove_if(cuts.begin(), cuts.end(),
                                [&](const CylinderCut& cut) {
                                  return std::any_of(cut.walls.begin(), cut.walls.end(),
                                                     [&](int w) { return plain.beside.count(w) > 0; });
                                }),
                 cuts.end());
      if (cuts.size() < before) {
        shell_trace("cavity: " + std::to_string(before - cuts.size()) +
                    " cuts along cylinders of or beside a thin part left unfilled");
      }
    }
    if (without.shape && !plain.shape && plain.beside.empty()) {
      std::vector<CylinderCut> plain_cuts = fillable(*without.shape, without.removed);
      if (!cuts.empty() && plain_cuts.size() == cuts.size()) {
        shell_trace("cavity: the cuts along cylinders filled on the body without its " +
                    std::to_string(without.roundings.size()) + " tight roundings, taken away before");
        const ShapePtr result = cavity_less_cuts(feature, body, removed, *without.shape, without.removed,
                                                 std::move(plain_cuts), without.roundings, thickness, join, from);
        if (result && is_valid(result->occt())) {
          return result;
        }
        shell_trace("cavity: that built nothing valid; the cuts are filled on the body with its roundings");
      }
    }
    return cavity_less_cuts(feature, body, removed, base, base_removed, std::move(cuts), {}, thickness, join, from);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& failure) {
    shell_trace(std::string("cavity: the geometry kernel raised ") + typeid(failure).name() + ": " +
                failure.what() + " looking for the cuts along cylinders");
    return nullptr;
  }
}

// A ball the body lies in whose sphere some of the body's kept faces lie on
// (the body kept only where it meets a ball, mitcad#4426): its centre, its
// radius and those faces (indices into the body).
struct BodyBall {
  gp_Pnt centre;
  double radius = 0.0;
  std::vector<int> faces;
};

// How much a face bends away from its outside across an edge of it, at the
// edge's middle: one over the radius it bends with there, above 0 where it
// bends into the material (a sphere round the material: one over its
// radius). None where the surface has no normal or curvature there.
std::optional<double> bend_across(const TopoDS_Face& face, const TopoDS_Edge& edge) {
  double first = 0, last = 0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
  const std::optional<gp_Dir> normal = normal_along(face, edge);
  if (pcurve.IsNull() || !normal) {
    return std::nullopt;
  }
  gp_Pnt2d uv;
  gp_Vec2d along;
  pcurve->D1((first + last) / 2, uv, along);
  const BRepAdaptor_Surface surface(face, false);
  gp_Pnt point;
  gp_Vec du, dv, duu, dvv, duv;
  surface.D2(uv.X(), uv.Y(), point, du, dv, duu, dvv, duv);
  gp_Vec across = gp_Vec(*normal).Crossed(du * along.X() + dv * along.Y());
  if (across.Magnitude() < 1.0e-12) {
    return std::nullopt;
  }
  across.Normalize();
  // The step (a, b) of the parameters whose move of the point is `across`.
  const double e = du.Dot(du);
  const double f = du.Dot(dv);
  const double g = dv.Dot(dv);
  const double determinant = e * g - f * f;
  if (determinant < 1.0e-24) {
    return std::nullopt;
  }
  const double a = (across.Dot(du) * g - across.Dot(dv) * f) / determinant;
  const double b = (across.Dot(dv) * e - across.Dot(du) * f) / determinant;
  return -(duu * (a * a) + duv * (2.0 * a * b) + dvv * (b * b)).Dot(gp_Vec(*normal));
}

// (mitcad#7287) Whether a face beside a ball's faces shows that the body is
// not a body kept in that ball: a face that goes on smoothly from the ball's
// across an edge and bends tighter than the ball (a rounding between the
// ball and another face). Extended past the edge, as the body without the
// ball's faces has it, it runs inside the ball and cuts away what the ball's
// face bounds there; the body without the ball's faces does not hold the
// body, and shell_within_balls builds nothing. A reporter's dome, every edge
// of its sphere rounded, spent the kernel's whole time limit there.
//
// Two faces a little off smooth can leave the neighbour outside
// the ball just past the edge, for no farther than twice the angle over the
// difference of the bends: no more than a hundredth of the ball's radius is
// taken for smooth.
bool rounded_into(const Shape& body, const BodyBall& ball, const EdgeFaces& edge_faces) {
  for (const int f : ball.faces) {
    for (TopExp_Explorer it(body.face(f), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      const int index = body.edge_index(edge);
      if (index < 0 || BRep_Tool::Degenerated(edge)) {
        continue;
      }
      for (const int g : edge_faces.at(index)) {
        if (std::find(ball.faces.begin(), ball.faces.end(), g) != ball.faces.end()) {
          continue;
        }
        const std::optional<gp_Dir> here = normal_along(body.face(f), edge);
        const std::optional<gp_Dir> there = normal_along(body.face(g), edge);
        const std::optional<double> bend = bend_across(body.face(g), edge);
        if (!here || !there || !bend) {
          continue;
        }
        const double tighter = *bend - 1.0 / ball.radius;
        if (tighter > 0.0 && 2.0 * here->Angle(*there) < 0.01 * ball.radius * tighter) {
          shell_trace("cavity: a ball's face is rounded into its neighbor (" + primary_name(body, f) + " into " +
                      primary_name(body, g) + "): the body is not one kept in that ball");
          return true;
        }
      }
    }
  }
  return false;
}

// The balls of the body: the spheres its faces lie on, with the material on
// their inside, that no vertex of the body lies outside of, none of whose
// faces is removed and none of whose edges is rounded (rounded_into; the
// volumes are compared afterwards, shell_within_balls).
std::vector<BodyBall> body_balls(const Shape& body, const std::set<int>& removed) {
  std::vector<BodyBall> balls;
  std::vector<bool> opened;
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f), false);
    if (surface.GetType() != GeomAbs_Sphere) {
      continue;
    }
    const gp_Sphere sphere = surface.Sphere();
    const double tolerance = kTolerance * std::max(1.0, sphere.Radius());
    std::size_t at = 0;
    while (at < balls.size() && !(balls[at].centre.Distance(sphere.Location()) < tolerance &&
                                   std::abs(balls[at].radius - sphere.Radius()) < tolerance)) {
      ++at;
    }
    if (at == balls.size()) {
      balls.push_back({sphere.Location(), sphere.Radius(), {}});
      opened.push_back(false);
    }
    balls[at].faces.push_back(f);
    opened[at] = opened[at] || removed.count(f) > 0;
  }
  std::vector<BodyBall> kept;
  if (balls.empty()) {
    return kept;
  }
  const EdgeFaces edge_faces(body);
  for (std::size_t i = 0; i < balls.size(); ++i) {
    const BodyBall& ball = balls[i];
    if (opened[i]) {
      continue;
    }
    // The material inside the sphere: the faces' normals out of it point
    // away from the centre.
    bool inside = true;
    for (const int f : ball.faces) {
      for (const Sample& sample : samples(body.face(f), 3)) {
        inside = inside && gp_Vec(ball.centre, sample.point).Dot(gp_Vec(sample.normal)) > 0.0;
      }
    }
    const double tolerance = kTolerance * std::max(1.0, ball.radius);
    for (TopExp_Explorer it(body.occt(), TopAbs_VERTEX); it.More() && inside; it.Next()) {
      const TopoDS_Vertex& vertex = TopoDS::Vertex(it.Current());
      inside = BRep_Tool::Pnt(vertex).Distance(ball.centre) <=
               ball.radius + std::max(tolerance, BRep_Tool::Tolerance(vertex));
    }
    if (inside && !rounded_into(body, ball, edge_faces)) {
      kept.push_back(ball);
    }
  }
  return kept;
}

// The ball as a solid of the given radius; null where it cannot be made.
TopoDS_Shape ball_solid(const gp_Pnt& centre, double radius) {
  BRepPrimAPI_MakeSphere make(gp_Ax2(centre, gp::DZ()), radius);
  make.Build();
  return make.IsDone() ? make.Shape() : TopoDS_Shape();
}

// The cavity of a body kept only where it meets balls (mitcad#4426): the body
// less C, where C is the cavity of the body without its faces on the balls
// (the faces round them extended over them, as the body was before it was
// kept inside the balls) kept inside each ball shrunk by the wall. A point is
// at least the wall away from the outside of the common part of two solids
// exactly when it is so from the outside of each, so the inside of the
// common part's wall is the common part of the insides of their walls: the
// same wall, without the geometry kernel's offset having to keep the
// body's own topology where the moved faces meet along edges the body has
// not (a block whose vertical edges a ball takes away entirely: its sides
// moved in meet again along those edges, and each strip of the ball between
// them is cut in two). Only balls the body without their faces kept inside
// them gives back exactly are used. Null where the body has none, or the
// cavity cannot be built so either.
ShapePtr shell_within_balls(const std::string& feature, const Shape& body, const std::set<int>& removed,
                            double thickness, GeomAbs_JoinType join, const Shape& from) {
  try {
    const std::vector<BodyBall> balls = body_balls(body, removed);
    if (balls.empty()) {
      return nullptr;
    }
    std::set<int> on_balls;
    std::vector<TopoDS_Shape> faces;
    for (const BodyBall& ball : balls) {
      for (const int f : ball.faces) {
        if (on_balls.insert(f).second) {
          faces.push_back(body.face(f));
        }
      }
      if (!(ball.radius > thickness + kTolerance)) {
        shell_trace("cavity: a ball the body lies in is not larger than the wall");
        return nullptr;
      }
    }
    if (static_cast<int>(on_balls.size()) >= body.face_count()) {
      return nullptr;
    }
    History history;
    const TopoDS_Shape plain = without_faces(body.occt(), faces, history);
    if (plain.IsNull()) {
      shell_trace("cavity: the " + std::to_string(faces.size()) + " faces on balls could not be taken away");
      return nullptr;
    }
    // The body is the body without those faces kept inside the balls: it
    // lies in each ball and in the body without them, and that kept inside
    // the balls holds as much as the body.
    const double volume = closed_volume_of(body.occt());
    const double tolerance = 1.0e-5 * std::max(1.0, volume);
    const auto outside = [&](const TopoDS_Shape& solid) {
      const double left = volume_less(body.occt(), solid);
      return !(left >= 0.0 && left < tolerance);
    };
    if (outside(plain)) {
      shell_trace("cavity: the body without its faces on balls does not hold the body");
      return nullptr;
    }
    TopoDS_Shape common = plain;
    for (const BodyBall& ball : balls) {
      const TopoDS_Shape whole = ball_solid(ball.centre, ball.radius);
      if (whole.IsNull() || outside(whole)) {
        shell_trace("cavity: the body does not lie in a ball its faces lie on");
        return nullptr;
      }
      BRepAlgoAPI_Common within;
      NCollection_List<TopoDS_Shape> arguments;
      arguments.Append(common);
      NCollection_List<TopoDS_Shape> tools;
      tools.Append(whole);
      within.SetArguments(arguments);
      within.SetTools(tools);
      within.SetNonDestructive(true);
      build(within);
      if (!within.IsDone() || within.HasErrors()) {
        return nullptr;
      }
      common = within.Shape();
    }
    if (std::abs(closed_volume_of(common) - volume) > tolerance) {
      shell_trace("cavity: the body without its faces on balls kept inside them is not the body");
      return nullptr;
    }
    shell_trace("cavity: " + std::to_string(faces.size()) + " faces on " + std::to_string(balls.size()) +
                " balls taken away");
    shell_dump("cavity-without-balls", plain);
    // The body without the faces, its faces named as those they came from,
    // and the removed faces' indices in it.
    const ShapeMap all = faces_of(plain);
    std::vector<Shape::NamedFace> named;
    std::vector<TopoDS_Shape> opened;
    for (int f = 0; f < body.face_count(); ++f) {
      if (on_balls.count(f) > 0) {
        continue;
      }
      for (const TopoDS_Shape& image : face_images({history}, body.face(f), all)) {
        named.push_back({image, body.face_names(f)});
        if (removed.count(f) > 0) {
          opened.push_back(image);
        }
      }
    }
    const ShapePtr filled = std::make_shared<Shape>(plain, named);
    std::set<int> removed_in_filled;
    for (const TopoDS_Shape& image : opened) {
      const int index = filled->face_index(image);
      if (index < 0) {
        return nullptr;
      }
      removed_in_filled.insert(index);
    }
    if (removed_in_filled.size() < removed.size()) {
      return nullptr;
    }
    // The balls shrunk by the wall, their faces named as the inside of the
    // wall of the body's faces on them.
    FilledCuts info;
    info.body = &body;
    info.removed = &removed;
    for (const BodyBall& ball : balls) {
      const TopoDS_Shape shrunk = ball_solid(ball.centre, ball.radius - thickness);
      if (shrunk.IsNull()) {
        return nullptr;
      }
      NameList names;
      for (const int f : ball.faces) {
        for (const std::string& name : body.face_names(f)) {
          const std::string inside = face_name(feature, "offset", name);
          if (std::find(names.begin(), names.end(), inside) == names.end()) {
            names.push_back(inside);
          }
        }
      }
      std::vector<Shape::NamedFace> ball_faces;
      for (TopExp_Explorer it(shrunk, TopAbs_FACE); it.More(); it.Next()) {
        ball_faces.push_back({it.Current(), names});
      }
      info.within.push_back(std::make_shared<Shape>(shrunk, ball_faces));
    }
    return cavity_shell_of(feature, *filled, removed_in_filled, thickness, join, from, &info);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& failure) {
    shell_trace(std::string("cavity: the geometry kernel raised ") + typeid(failure).name() + ": " +
                failure.what() + " taking the faces on balls away");
    return nullptr;
  }
}

} // namespace

std::vector<int> narrow_beside_concave_edges(const Shape& body, const std::set<int>& removed, double thickness) {
  std::vector<int> found;
  if (!(thickness > 0.0)) {
    return found;
  }
  const EdgeFaces edge_faces(body);
  // Whether face `f` meets another kept face along a concave edge.
  const auto beside_concave_edge = [&](int f) {
    for (TopExp_Explorer e(body.face(f), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      const int index = body.edge_index(edge);
      if (index < 0 || BRep_Tool::Degenerated(edge)) {
        continue;
      }
      for (const int g : edge_faces.at(index)) {
        if (g != f && removed.count(g) == 0 && crease(edge, body.face(f), body.face(g)) == Crease::Concave) {
          return true;
        }
      }
    }
    return false;
  };
  for (int f = 0; f < body.face_count(); ++f) {
    throw_if_cancelled();
    if (removed.count(f) == 0 && beside_concave_edge(f) && narrow(body.face(f), 0.5 * thickness)) {
      found.push_back(f);
    }
  }
  return found;
}

TopoDS_Face moved_face_beyond(const TopoDS_Face& face, const Bnd_Box& box, double by, double reach) {
  return moved_beyond(face, box, by, reach);
}

bool narrow_parts_gone(const Shape& body, const NarrowParts& narrow) {
  if (!narrow.shape) {
    return false;
  }
  CavityLaps laps;
  const bool gone = !(volume_change(body.occt(), narrow.shape->occt(), narrow.allowed) > narrow.allowed);
  laps.mark("the body without all the narrow parts measured");
  if (!gone) {
    shell_trace("the parts narrower than the wall beside a concave edge taken away change the body by more than "
                "the wall times their area");
  }
  return gone;
}

std::vector<int> passed_by_sharp_wall(const Shape& body, const std::set<int>& removed,
                                      const std::vector<int>& faces, double thickness) {
  std::vector<int> passed;
  if (!(thickness > 0.0)) {
    return passed;
  }
  // An edge the face's inside draws back from, and how far.
  struct Receding {
    TopoDS_Edge edge;
    double by = 0.0;
  };
  const EdgeFaces edge_faces(body);
  for (const int f : faces) {
    throw_if_cancelled();
    const TopoDS_Face& face = body.face(f);
    std::vector<Receding> receding;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      const int index = body.edge_index(edge);
      if (index < 0 || BRep_Tool::Degenerated(edge)) {
        continue;
      }
      for (const int g : edge_faces.at(index)) {
        if (g == f || removed.count(g) > 0 || crease(edge, face, body.face(g)) != Crease::Convex) {
          continue;
        }
        const std::optional<gp_Dir> own = normal_along(face, edge);
        const std::optional<gp_Dir> other = normal_along(body.face(g), edge);
        if (own && other) {
          receding.push_back({edge, thickness * std::tan(0.5 * own->Angle(*other))});
        }
      }
    }
    if (receding.empty()) {
      continue;
    }
    // (Its edges too: a sliver has no point on the samples' grid.)
    std::vector<gp_Pnt> points = edge_points(face);
    for (const Sample& sample : samples(face)) {
      points.push_back(sample.point);
    }
    const auto is_passed = [&](const gp_Pnt& point) {
      const TopoDS_Shape vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
      return std::any_of(receding.begin(), receding.end(), [&](const Receding& from) {
        BRepExtrema_DistShapeShape distance(vertex, from.edge);
        return distance.IsDone() && distance.NbSolution() > 0 && distance.Value() <= from.by + kTolerance;
      });
    };
    if (!points.empty() && std::all_of(points.begin(), points.end(), is_passed)) {
      passed.push_back(f);
    }
  }
  return passed;
}

NarrowParts without_narrow_parts(const Shape& body, const std::set<int>& removed, double thickness, bool measure) {
  NarrowParts out;
  CavityLaps laps;
  const std::vector<int> narrow_faces = narrow_beside_concave_edges(body, removed, thickness);
  if (narrow_faces.empty()) {
    return out;
  }
  // The parts grown from them as the thin parts are (the step and the
  // plate's sides beside it).
  std::set<int> part_faces;
  for (const std::vector<int>& part :
       thin_parts(body, std::set<int>(narrow_faces.begin(), narrow_faces.end()), removed, thickness)) {
    part_faces.insert(part.begin(), part.end());
  }
  if (part_faces.empty()) {
    return out;
  }
  std::vector<TopoDS_Shape> faces;
  double area = 0.0;
  for (const int f : part_faces) {
    faces.push_back(body.face(f));
    area += face_area(body.face(f));
  }
  History history;
  laps.mark("all the narrow parts looked for");
  const TopoDS_Shape plain = without_faces(body.occt(), faces, history);
  laps.mark("all the narrow parts taken away by the kernel");
  if (plain.IsNull()) {
    shell_trace("the parts narrower than the wall beside a concave edge could not be taken away");
    return out;
  }
  const ShapeMap all = faces_of(plain);
  std::vector<Shape::NamedFace> named;
  std::vector<TopoDS_Shape> removed_images;
  for (int f = 0; f < body.face_count(); ++f) {
    for (const TopoDS_Shape& image : face_images({history}, body.face(f), all)) {
      named.push_back({image, body.face_names(f)});
      if (removed.count(f) > 0) {
        removed_images.push_back(image);
      }
    }
  }
  ShapePtr shape = std::make_shared<Shape>(plain, named);
  std::set<int> removed_in;
  for (const TopoDS_Shape& image : removed_images) {
    const int index = shape->face_index(image);
    if (index < 0) {
      return out;
    }
    removed_in.insert(index);
  }
  if (removed_in.size() < removed.size()) {
    return out;
  }
  // As in cavity_shell_of: a part no thicker than twice the wall holds less
  // than the wall times the area of its faces.
  out.allowed = thickness * area + kTolerance;
  out.shape = std::move(shape);
  if (measure && !narrow_parts_gone(body, out)) {
    return NarrowParts();
  }
  out.removed = std::move(removed_in);
  out.parts.assign(part_faces.begin(), part_faces.end());
  return out;
}

std::vector<int> standing_part_of(const Shape& body, int seed, const std::set<int>& removed) {
  const EdgeFaces edge_faces(body);
  return standing_part(body, seed, removed, edge_faces);
}

ShapePtr shell_by_cavity(const std::string& feature, const Shape& body, const std::set<int>& removed,
                         double thickness, GeomAbs_JoinType join, const Shape& from, bool rebuilt_only) {
  // (mitcad#4445) A step whose hollowed body is not valid does not stop the
  // steps after it: the shell would refuse it as an invalid shape before the
  // next step had run. Where no later step builds a valid one, the first
  // invalid result is returned, and the shell refuses it as before.
  ShapePtr invalid;
  const auto valid = [&invalid](ShapePtr result, const char* step) {
    // (mitcad#6268: an error the kernel raises in it is that check's.)
    cavity_stop_now.checking = kSolidUnchecked;
    const bool sound = !result || is_valid(result->occt());
    cavity_stop_now.checking = nullptr;
    if (!sound) {
      shell_trace(std::string("cavity: ") + step + " gave an invalid shape; the next step is tried");
      if (!invalid) {
        invalid = std::move(result);
      }
      return ShapePtr();
    }
    return result;
  };
  // (mitcad#5337) Without the cavity of the body as it is where the shell
  // asks only for the ways that rebuild the body's edges.
  CavityLaps laps;
  WithoutRoundings without;
  ShapePtr result = rebuilt_only
                        ? ShapePtr()
                        : valid(cavity_shell_of(feature, body, removed, thickness, join, from, nullptr, &without),
                                "the cavity of the body");
  laps.mark("the way of the body as it is, whole");
  if (!result) {
    // (mitcad#2968) The cuts along cylinders filled, and grown by the wall.
    result = valid(shell_by_filled_cuts(feature, body, removed, thickness, join, from, without),
                   "the cavity with the cuts along cylinders filled");
    laps.mark("the way of the cuts along cylinders filled, whole");
  }
  if (!result) {
    // (mitcad#4426) The body without its faces on balls it lies in, the
    // cavity kept inside the balls shrunk by the wall.
    result = valid(shell_within_balls(feature, body, removed, thickness, join, from),
                   "the cavity kept inside the balls");
    laps.mark("the way of the balls the body lies in, whole");
  }
  return result ? result : invalid;
}

namespace {

// How far a face's wall may differ from the body's depth down to an opening
// and still be the body itself there (mitcad#3891): a micrometre.
constexpr double kExactWall = 1.0e-3;

// The distance measured (mitcad#6268): one the geometry kernel did not find
// is an error as one it raises, so that a note does not take the face for
// measured.
double found_distance(const BRepExtrema_DistShapeShape& distance) {
  if (!distance.IsDone() || distance.NbSolution() == 0) {
    throw Standard_Failure("no distance found");
  }
  return distance.Value();
}

// The distance to the faces, none found an error as found_distance has it.
template <class What>
double found_distance(DistanceTo& faces, const What& what) {
  const std::optional<double> distance = faces.distance(what);
  if (!distance) {
    throw Standard_Failure("no distance found");
  }
  return *distance;
}

// At most this many pieces of a face are looked at in surely_apart.
constexpr int kApartPieces = 64;

// A box round the surface over [u1, u2] x [v1, v2], for surely_apart. That of
// a B-spline surface (`spline`, null for others) is its poles' once it is cut
// to those parameters: the geometry kernel's own box of a stretch takes the
// poles of every knot span the stretch touches, and does not get smaller
// where a piece within one span is halved. Void where the piece has no
// extent.
Bnd_Box piece_box(const BRepAdaptor_Surface& surface, const occ::handle<Geom_BSplineSurface>& spline, double u1,
                  double u2, double v1, double v2) {
  Bnd_Box box;
  if (spline.IsNull()) {
    BndLib_AddSurface::Add(surface, u1, u2, v1, v2, 0.0, box);
    return box;
  }
  const occ::handle<Geom_BSplineSurface> part = occ::down_cast<Geom_BSplineSurface>(spline->Copy());
  double first_u = 0, last_u = 0, first_v = 0, last_v = 0;
  part->Bounds(first_u, last_u, first_v, last_v);
  if (!part->IsUPeriodic()) {
    u1 = std::max(u1, first_u);
    u2 = std::min(u2, last_u);
  }
  if (!part->IsVPeriodic()) {
    v1 = std::max(v1, first_v);
    v2 = std::min(v2, last_v);
  }
  if (!(u2 - u1 > Precision::PConfusion()) || !(v2 - v1 > Precision::PConfusion())) {
    return box;
  }
  part->Segment(u1, u2, v1, v2);
  for (int i = 1; i <= part->NbUPoles(); ++i) {
    for (int j = 1; j <= part->NbVPoles(); ++j) {
      box.Add(part->Pole(i, j));
    }
  }
  return box;
}

// (mitcad#7190) Whether every point of the face is further than `limit` from
// the faces of `others`, shown without measuring face against face (which
// takes the geometry kernel tens of milliseconds for each pair of spline
// faces): a piece of the face lies in a ball round the middle of its box, and
// is as far as that middle is, less the ball's radius; a piece this does not
// settle is halved. False where it is not shown, not that they are nearer.
// `points` counts the distances measured, each some milliseconds where the
// others are offsets of splines.
bool surely_apart(const TopoDS_Face& face, DistanceTo& others, double limit, int& points) {
  struct Piece {
    double u1, u2, v1, v2;
  };
  try {
    Piece whole{};
    BRepTools::UVBounds(face, whole.u1, whole.u2, whole.v1, whole.v2);
    const BRepAdaptor_Surface surface(face, false);
    const occ::handle<Geom_BSplineSurface> spline =
        surface.GetType() == GeomAbs_BSplineSurface ? surface.BSpline() : occ::handle<Geom_BSplineSurface>();
    std::vector<Piece> pieces{whole};
    // The largest distance measured. A piece whose ball is larger than that
    // is halved unmeasured: the pieces of a face lie about as far as each
    // other.
    std::optional<double> farthest;
    for (int looked = 0; !pieces.empty(); ++looked) {
      if (looked == kApartPieces) {
        return false;
      }
      const Piece piece = pieces.back();
      pieces.pop_back();
      const Bnd_Box box = piece_box(surface, spline, piece.u1, piece.u2, piece.v1, piece.v2);
      if (box.IsVoid() || box.IsOpen()) {
        return false;
      }
      const gp_Pnt low = box.CornerMin();
      const gp_Pnt high = box.CornerMax();
      // (A tenth more where the box is that of points on the surface.)
      const double radius = (spline.IsNull() ? 1.1 : 1.0) * 0.5 * low.Distance(high);
      if (!farthest || *farthest > radius + limit) {
        const gp_Pnt middle((gp_Vec(low.XYZ()) + gp_Vec(high.XYZ())).XYZ() * 0.5);
        ++points;
        const std::optional<double> distance = others.distance(middle);
        if (!distance) {
          return false;
        }
        if (*distance > radius + limit) {
          continue;
        }
        farthest = std::max(farthest.value_or(0.0), *distance);
      }
      const double u = 0.5 * (piece.u1 + piece.u2);
      const double v = 0.5 * (piece.v1 + piece.v2);
      const double along_u = surface.Value(piece.u1, v).Distance(surface.Value(u, v)) +
                             surface.Value(u, v).Distance(surface.Value(piece.u2, v));
      const double along_v = surface.Value(u, piece.v1).Distance(surface.Value(u, v)) +
                             surface.Value(u, v).Distance(surface.Value(u, piece.v2));
      if (along_u >= along_v) {
        pieces.push_back({piece.u1, u, piece.v1, piece.v2});
        pieces.push_back({u, piece.u2, piece.v1, piece.v2});
      } else {
        pieces.push_back({piece.u1, piece.u2, piece.v1, v});
        pieces.push_back({piece.u1, piece.u2, v, piece.v2});
      }
    }
    return true;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    return false;
  }
}

// Samples along each parameter for the faces whose wall reaches an opening:
// as many as wall_through_opening takes, so that a narrow face has some (a
// ring 5 wide round a vase 116 across gets none of a 5 by 5 grid over its
// bounds).
constexpr int kExactWallSamples = 15;

// The samples of a face for walls_to_openings' covered faces: the usual
// ones, or the denser grid where the usual one misses the face.
std::vector<Sample> wall_samples(const TopoDS_Face& face) {
  std::vector<Sample> points = samples(face);
  return points.empty() ? samples(face, kExactWallSamples) : points;
}

// (mitcad#3891) The missing faces (index into `body`, without an inside of
// the wall) whose part is no more than the walls the shell asks for, ending
// on an opening: no wall is missing there, and nothing is left solid beyond
// them.
//   - A kept face whose wall reaches exactly to an opening: under every
//     sample of it, along its normal into the material, the body ends first
//     on a removed face, as deep as the face's wall. Its inside lies on the
//     opening (where it has none, the body under it is that wall).
//   - A missing face whose inside would lie within the wall of such a face:
//     the point its wall deep under every sample of it is in the body and no
//     further from one of those faces than that face's wall (a plate's side
//     under a step whose wall is the plate).
// A part thinner than two walls with both its faces kept, or a face whose
// inside runs past it, is not among them.
//
// (mitcad#6268) `unmeasured` are the missing faces for which the geometry
// kernel could not tell: it raised an error measuring the face, or the face
// is covered only if the wall of a face it could not measure reaches
// exactly to an opening.
struct WholeWalls {
  std::set<int> whole;
  std::set<int> unmeasured;
};

template <typename WallOf>
WholeWalls walls_to_openings(const Shape& body, const std::set<int>& removed, const std::vector<int>& missing,
                             const WallOf& wall_of) {
  WholeWalls out;
  if (removed.empty() || missing.empty()) {
    return out;
  }
  std::optional<Rays> rays;
  if (!kernel_measured("the body's faces loaded for the walls' notes", [&] { rays.emplace(body); })) {
    out.unmeasured.insert(missing.begin(), missing.end());
    return out;
  }
  std::vector<int> exact;
  std::vector<int> unknown;
  for (int f = 0; f < body.face_count(); ++f) {
    if (removed.count(f) > 0) {
      continue;
    }
    throw_if_cancelled();
    bool all = false;
    const bool measured = kernel_measured("the depth of the body under " + primary_name(body, f), [&] {
      const double wall = wall_of(f);
      visit_samples(body.face(f), kExactWallSamples, [&](const Sample& sample) {
        const auto hit = rays->first(sample, wall + 2 * kExactWall);
        all = hit && removed.count(hit->first) > 0 && std::abs(hit->second - wall) <= kExactWall;
        return all;
      });
    });
    if (!measured) {
      unknown.push_back(f);
    } else if (all) {
      exact.push_back(f);
    }
  }
  if (exact.empty() && unknown.empty()) {
    return out;
  }
  for (int f : missing) {
    if (std::find(exact.begin(), exact.end(), f) != exact.end()) {
      out.whole.insert(f);
    }
  }
  std::optional<BRepClass3d_SolidClassifier> classifier;
  if (!kernel_measured("the body loaded for the walls' notes", [&] { classifier.emplace(body.occt()); })) {
    for (int f : missing) {
      if (out.whole.count(f) == 0) {
        out.unmeasured.insert(f);
      }
    }
    return out;
  }
  // Whether the inside of face f would lie within the walls of `walls`.
  const auto covered_by = [&](int f, const std::vector<int>& walls) {
    const double wall = wall_of(f);
    const std::vector<Sample> points = wall_samples(body.face(f));
    for (const Sample& sample : points) {
      const gp_Pnt inside = sample.point.Translated(gp_Vec(sample.normal) * -wall);
      classifier->Perform(inside, kTolerance);
      if (classifier->State() == TopAbs_OUT) {
        return false;
      }
      const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(inside).Vertex();
      const bool within = std::any_of(walls.begin(), walls.end(), [&](int e) {
        return e != f && found_distance(BRepExtrema_DistShapeShape(vertex, body.face(e))) <= wall_of(e) + kExactWall;
      });
      if (!within) {
        return false;
      }
    }
    return !points.empty();
  };
  std::vector<int> perhaps = exact;
  perhaps.insert(perhaps.end(), unknown.begin(), unknown.end());
  for (int f : missing) {
    if (out.whole.count(f) > 0) {
      continue;
    }
    throw_if_cancelled();
    bool covered = false;
    bool unsure = std::find(unknown.begin(), unknown.end(), f) != unknown.end();
    const bool measured = kernel_measured("the walls over the inside of " + primary_name(body, f), [&] {
      covered = covered_by(f, exact);
      if (!covered && !unsure && !unknown.empty()) {
        unsure = covered_by(f, perhaps);
      }
    });
    if (measured && covered) {
      out.whole.insert(f);
    } else if (!measured || unsure) {
      out.unmeasured.insert(f);
    }
  }
  return out;
}

// Samples along each parameter for closes_up.
constexpr int kRoundingSamples = 7;

// (mitcad#3984) Whether a face is a rounding that closes up as a whole under
// a wall of `wall`: at every sample inside it, it curves away from its
// outside with a radius no larger than the wall (within a hundredth of it,
// as wall_thinner: a rounding approximated on a lofted side is a little
// off its radius). Its inside then shrinks to the line of its centres and
// the inside of the wall meets in an edge there, not past a face too small
// to follow (a rim rounding of 2 under a 2 mm wall).
bool closes_up(const TopoDS_Face& face, double wall) {
  const BRepAdaptor_Surface adaptor(face, false);
  if (adaptor.GetType() == GeomAbs_Plane) {
    return false;
  }
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return false;
  }
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const double outward = face.Orientation() == TopAbs_REVERSED ? -1.0 : 1.0;
  const double reach = wall + std::max(kTolerance, 0.01 * wall);
  const double tolerance = BRep_Tool::Tolerance(face);
  BRepClass_FaceClassifier classifier;
  GeomLProp_SLProps props(surface, 2, 1.0e-9);
  int inside = 0;
  for (int i = 0; i < kRoundingSamples; ++i) {
    for (int j = 0; j < kRoundingSamples; ++j) {
      const double u = u1 + (u2 - u1) * (i + 0.5) / kRoundingSamples;
      const double v = v1 + (v2 - v1) * (j + 0.5) / kRoundingSamples;
      classifier.Perform(face, gp_Pnt2d(u, v), tolerance);
      if (classifier.State() != TopAbs_IN) {
        continue;
      }
      props.SetParameters(u, v);
      if (!props.IsCurvatureDefined()) {
        return false;
      }
      // A positive curvature bends towards the surface's normal: the
      // tighter of the two that bend away from the outside.
      double tightest = 0.0;
      for (const double k : {props.MaxCurvature(), props.MinCurvature()}) {
        if (k * outward < 0) {
          tightest = std::max(tightest, std::abs(k));
        }
      }
      if (tightest <= 0.0 || 1.0 / tightest > reach) {
        return false;
      }
      ++inside;
    }
  }
  return inside > 0;
}

} // namespace

void note_missing_walls(const std::string& feature, const Shape& body, const std::set<int>& removed,
                        double thickness, Shape& result, const std::map<int, double>& own) {
  // The wall of each face: its own thickness or the shell's.
  const auto wall_of = [&](int f) {
    const auto it = own.find(f);
    return it != own.end() ? it->second : thickness;
  };
  std::vector<int> missing;
  for (int f = 0; f < body.face_count(); ++f) {
    if (removed.count(f) > 0 || body.face_names(f).empty()) {
      continue;
    }
    bool offset = false;
    for (const std::string& name : body.face_names(f)) {
      offset = offset || !result.find_faces(face_name(feature, "offset", name)).empty();
    }
    if (!offset) {
      missing.push_back(f);
    }
  }
  if (missing.empty()) {
    return;
  }
  if (shell_tracing()) {
    // (mitcad#4486) Which faces have no offset named after them, and the
    // names the inside of the wall has.
    std::string listed;
    for (const int f : missing) {
      listed += " " + primary_name(body, f);
    }
    std::string inside;
    for (int i = 0; i < result.face_count(); ++i) {
      for (const std::string& name : result.face_names(i)) {
        inside += " " + name;
      }
    }
    shell_trace("walls' notes: no offset named after" + listed + "; the result's names:" + inside);
  }
  // (mitcad#3891) Faces whose part is the walls asked for, down to an
  // opening: neither left solid nor run past.
  //
  // (mitcad#6268) The wall is built and checked: what is measured from here
  // on serves the notes alone. A face the geometry kernel raises an error on
  // is noted as not measured, and the wall stays.
  const WholeWalls walls = walls_to_openings(body, removed, missing, wall_of);
  std::set<int> unmeasured = walls.unmeasured;
  // The inside of the wall.
  const std::string inner_prefix = feature + ":offset(";
  BRep_Builder builder;
  TopoDS_Compound inner;
  builder.MakeCompound(inner);
  bool hollowed = false;
  for (int i = 0; i < result.face_count(); ++i) {
    const NameList& names = result.face_names(i);
    if (std::any_of(names.begin(), names.end(),
                    [&](const std::string& name) { return name.rfind(inner_prefix, 0) == 0; })) {
      builder.Add(inner, result.face(i));
      hollowed = true;
    }
  }
  // (Loaded once: on a pot of 506 faces, 420 of them roundings that vanish in
  // the wall, a new distance for every sample loaded it over ten thousand
  // times, long after the wall was built, mitcad#7190.)
  DistanceTo inside(inner);
  // (mitcad#7190) The corners of the openings, and for the trace how many
  // faces were measured against the inside of the wall face by face and how
  // many points were.
  ShapeMap at_opening;
  for (const int f : removed) {
    TopExp::MapShapes(body.face(f), TopAbs_VERTEX, at_opening);
  }
  int whole_faces = 0;
  int points = 0;
  std::vector<std::string> solid;
  std::vector<std::string> past;
  // (mitcad#3984) The roundings that close up at the wall (closes_up).
  std::vector<std::string> closing;
  // The faces the wall is thinner than given beside, how thin it gets, and
  // by how much it is thinner than given (the largest given of them).
  std::vector<std::string> thinner;
  double thinnest = thickness;
  double given = 0.0;
  double shortfall = 0.0;
  for (int f : missing) {
    throw_if_cancelled();
    const double wall = wall_of(f);
    // (mitcad#7190) A rounding that closes up under the wall is no nearer to
    // the inside of the wall than the wall: the walls of the faces it runs
    // between meet w / sin(a) from the crease it rounds, the rounding of
    // radius r reaches r / sin(a) - r from it, and (w - r) / sin(a) + r is no
    // less than w (a half the angle between the faces, r no more than w).
    // So where its samples show the wall there too, it is not measured face
    // against face, which took most of the time of a body with hundreds of
    // roundings. Not where it meets an opening, be it at a corner alone: it
    // rounds the edge of a face without a wall there; nor where faces have
    // walls of their own thickness.
    bool wall_shown = false;
    if (walls.whole.count(f) == 0 && unmeasured.count(f) == 0) {
      bool far = !hollowed;
      bool closes = false;
      double nearest = std::numeric_limits<double>::infinity();
      const bool measured = kernel_measured("the inside of the wall under " + primary_name(body, f), [&] {
        // (A point is no further from the inside of the wall than another
        // point is, and the way between them: near enough to one measured,
        // it is not far, unmeasured.)
        const double far_from = 2 * wall + kTolerance;
        std::vector<std::pair<gp_Pnt, double>> known;
        for (const Sample& sample : hollowed ? samples(body.face(f)) : std::vector<Sample>()) {
          if (std::any_of(known.begin(), known.end(), [&](const std::pair<gp_Pnt, double>& other) {
                return other.second + other.first.Distance(sample.point) <= far_from;
              })) {
            continue;
          }
          ++points;
          const double distance = found_distance(inside, sample.point);
          if (distance > far_from) {
            far = true;
            break;
          }
          known.emplace_back(sample.point, distance);
          nearest = std::min(nearest, distance);
        }
        closes = !far && closes_up(body.face(f), wall);
      });
      if (!measured) {
        unmeasured.insert(f);
      } else if (far) {
        solid.push_back(primary_name(body, f));
      } else if (closes) {
        closing.push_back(primary_name(body, f));
        bool at_an_opening = false;
        for (TopExp_Explorer v(body.face(f), TopAbs_VERTEX); v.More() && !at_an_opening; v.Next()) {
          at_an_opening = at_opening.Contains(v.Current());
        }
        wall_shown = hollowed && own.empty() && !at_an_opening && std::isfinite(nearest) &&
                     !wall_thinner(nearest, wall) && !refusal_asked("shell wall notes");
      } else {
        past.push_back(primary_name(body, f));
      }
    }
    if (hollowed && !wall_shown) {
      ++whole_faces;
      double distance = 0.0;
      const bool measured = kernel_measured("the wall beside " + primary_name(body, f), [&] {
        // (A test's error here, as mitcad#6107's: MITCAD_TEST_OCCT_REFUSES
        // "shell wall notes".)
        if (refusal_asked("shell wall notes")) {
          throw Standard_Failure("");
        }
        distance = found_distance(inside, body.face(f));
      });
      if (!measured) {
        unmeasured.insert(f);
      } else if (wall_thinner(distance, wall)) {
        thinner.push_back(primary_name(body, f));
        thinnest = thinner.size() == 1 ? distance : std::min(thinnest, distance);
        given = std::max(given, wall);
        shortfall = std::max(shortfall, wall - distance);
      }
    }
  }
  shell_trace("walls' notes: " + std::to_string(missing.size()) + " faces without an inside of the wall, " +
              std::to_string(whole_faces) + " of them measured face against face, and " + std::to_string(points) +
              " points");
  std::sort(solid.begin(), solid.end());
  std::sort(past.begin(), past.end());
  if (!solid.empty()) {
    // (In plain words, the faces painted: mitcad#1612.)
    result.add_note("the wall does not fit under " + faces_counted(solid) +
                        (solid.size() == 1 ? "; it is" : "; the body is") + " left solid there",
                    face_places(solid));
  }
  if (!past.empty()) {
    result.add_note("the inside of the wall runs past " + faces_counted(past) +
                        (past.size() == 1 ? ", which is" : ", which are") +
                        " too small or too tightly curved for it to follow",
                    face_places(past));
  }
  if (!closing.empty()) {
    std::sort(closing.begin(), closing.end());
    // (In plain words: a rounding's radius no larger than the wall.)
    result.add_note(closing.size() == 1
                        ? std::string("a rounding closes up at this wall thickness, which is not less than its radius;"
                                      " the inside of the wall meets in an edge there")
                        : "a rounding over " + faces_counted(closing) +
                              " closes up at this wall thickness, which is not less than its radius;"
                              " the inside of the wall meets in an edge there",
                    face_places(closing));
  }
  if (!thinner.empty()) {
    std::sort(thinner.begin(), thinner.end());
    char amounts[96];
    std::snprintf(amounts, sizeof amounts, "the wall is thinner than %g mm beside ", given);
    result.add_note(amounts + faces_counted(thinner) + thinning_amounts(thinnest, shortfall),
                    face_places(thinner));
  }
  if (!unmeasured.empty()) {
    std::vector<std::string> names;
    for (const int f : unmeasured) {
      names.push_back(primary_name(body, f));
    }
    std::sort(names.begin(), names.end());
    result.add_note("the wall could not be measured beside " + faces_counted(names) +
                        "; it may not be as thick as given there",
                    face_places(names));
  }
}

std::optional<WallThroughOpening> wall_through_opening(const Shape& body, int face, const std::set<int>& removed,
                                                       double wall) {
  if (face < 0 || face >= body.face_count() || removed.empty() || wall <= 0.0) {
    return std::nullopt;
  }
  // Denser than the cavity's samples: a narrow face (a flange's top round a
  // cone) gets points of its own.
  constexpr int kOpeningSamples = 15;
  Rays rays(body);
  std::optional<WallThroughOpening> least;
  for (const Sample& sample : samples(body.face(face), kOpeningSamples)) {
    throw_if_cancelled();
    const auto hit = rays.first(sample, wall);
    if (!hit || removed.count(hit->first) == 0 || hit->second >= wall - kTolerance) {
      continue;
    }
    if (!least || hit->second < least->depth) {
      least = WallThroughOpening{hit->first, hit->second,
                                 sample.point.Translated(gp_Vec(sample.normal) * -hit->second)};
    }
  }
  return least;
}

namespace {

std::string crossing_error(std::vector<std::string> faces, bool leaves_gap = false) {
  faces.erase(std::remove(faces.begin(), faces.end(), std::string()), faces.end());
  std::sort(faces.begin(), faces.end());
  faces.erase(std::unique(faces.begin(), faces.end()), faces.end());
  const std::string message = leaves_gap
      ? "shell failed; the wall would leave a gap between faces that are closer together than twice its thickness"
      : "shell failed; the inside of the wall would cross itself where faces are closer together than twice its thickness";
  return placed_error(message, faces.empty() ? message : message + " (" + faces_phrase(faces) + ")",
                      face_places(faces));
}

// The offset faces with section edges in the volume maker's intersections.
// The places use their source names so they can be painted on the body.
std::vector<std::string> crossing_source_faces(const std::string& feature, const Shape& offset,
                                               BOPAlgo_MakerVolume& maker) {
  BOPDS_DS* intersections = maker.PDS();
  if (intersections == nullptr) {
    return {};
  }
  const std::string prefix = face_name(feature, "offset") + "(";
  std::vector<std::string> faces;
  const auto has_section = [](const BOPDS_Curve& curve) {
    const auto& blocks = curve.PaveBlocks();
    return std::any_of(blocks.begin(), blocks.end(), [](const occ::handle<BOPDS_PaveBlock>& block) {
      return block->HasEdge();
    });
  };
  for (const BOPDS_InterfFF& pair : intersections->InterfFF()) {
    if (!std::any_of(pair.Curves().begin(), pair.Curves().end(), has_section)) {
      continue;
    }
    for (const int index : {pair.Index1(), pair.Index2()}) {
      const int face = offset.face_index(intersections->Shape(index));
      if (face < 0) {
        continue;
      }
      for (const std::string& name : offset.face_names(face)) {
        if (name.rfind(prefix, 0) == 0 && name.back() == ')') {
          faces.push_back(name.substr(prefix.size(), name.size() - prefix.size() - 1));
        }
      }
    }
  }
  return faces;
}

// How many times the closed shells of `shape` wind round the point, counted
// along the ray from it in direction `along`: +1 for each face the ray
// leaves the material through, -1 for each it enters it through. 1 inside
// a valid solid, 0 outside; 2 where faces that cross each other enclose it
// twice. None where the ray grazes a face or meets one at its boundary.
std::optional<int> winding(IntCurvesFace_ShapeIntersector& hits, const gp_Pnt& point, const gp_Dir& along) {
  hits.Perform(gp_Lin(point, along), 0.0, 1.0e7);
  int count = 0;
  for (int i = 1; i <= hits.NbPnt(); ++i) {
    if (hits.State(i) != TopAbs_IN) {
      return std::nullopt;
    }
    const TopoDS_Face& face = hits.Face(i);
    const BRepAdaptor_Surface surface(face, false);
    gp_Pnt at;
    gp_Vec du, dv;
    surface.D1(hits.UParameter(i), hits.VParameter(i), at, du, dv);
    gp_Vec normal = du.Crossed(dv);
    if (normal.Magnitude() < 1.0e-12) {
      return std::nullopt;
    }
    normal.Normalize();
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    const double dot = normal.Dot(gp_Vec(along));
    if (std::abs(dot) < 1.0e-3) {
      return std::nullopt;
    }
    count += dot > 0.0 ? 1 : -1;
  }
  return count;
}

} // namespace

std::string open_wall_crossing_error(const Shape& body, const std::set<int>& removed, double thickness,
                                    const TopoDS_Shape& wall) {
  try {
    Rays rays(body);
    IntCurvesFace_ShapeIntersector wall_hits;
    wall_hits.Load(wall, 1.0e-7);
    // Across less than twice the wall (a hundredth of a percent less, so
    // that the middle lies inside the wall, not on its inside face).
    const double reach = 2.0 * thickness * (1.0 - 1.0e-4);
    // Directions for the count where the first grazes a face.
    const gp_Dir skew[] = {gp_Dir(0.5773, 0.5774, 0.5776), gp_Dir(-0.2673, 0.5345, 0.8018)};
    int checked = 0;
    for (int f = 0; f < body.face_count(); ++f) {
      if (removed.count(f) > 0) {
        continue;
      }
      for (const Sample& sample : samples(body.face(f))) {
        throw_if_cancelled();
        const auto hit = rays.first(sample, reach);
        if (!hit || removed.count(hit->first) > 0) {
          continue;
        }
        const gp_Pnt middle = sample.point.Translated(gp_Vec(sample.normal.Reversed()) * (0.5 * hit->second));
        std::optional<int> count = winding(wall_hits, middle, sample.normal);
        for (const gp_Dir& along : skew) {
          if (!count) {
            count = winding(wall_hits, middle, along);
          }
        }
        // The point belongs to the wall once: a wall that leaves it out, or
        // encloses it twice (two tubes of wall crossing, the overlap counted
        // twice), is wrong.
        if (count && *count != 1) {
          shell_trace(std::string("the wall's inside crosses itself: the wall ") +
                      (*count == 0 ? "leaves out" : "encloses more than once") +
                      " a point between two faces nearer than twice the wall");
          return crossing_error({primary_name(body, f), primary_name(body, hit->first)}, *count == 0);
        }
        if (++checked >= kMostWallChecks) {
          return {};
        }
      }
    }
    return {};
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    return {};
  }
}

bool offset_meets_body(const TopoDS_Shape& body, const TopoDS_Shape& offset) {
  try {
    BRepAlgoAPI_Section section;
    section.Init1(body);
    section.Init2(offset);
    section.Approximation(false);
    section.ComputePCurveOn1(false);
    section.ComputePCurveOn2(false);
    build(section);
    if (!section.IsDone() || section.HasErrors()) {
      return false;
    }
    return TopExp_Explorer(section.Shape(), TopAbs_EDGE).More() ||
           TopExp_Explorer(section.Shape(), TopAbs_VERTEX).More();
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    return false;
  }
}

std::string offset_crossing_error(const std::string& feature, const Shape& offset) {
  try {
    // One closed shell only: an offset of a body with a void in it has two,
    // and the volume inside the inner one is no overlap.
    int shells = 0;
    for (TopExp_Explorer s(offset.occt(), TopAbs_SHELL); s.More(); s.Next()) {
      ++shells;
    }
    if (shells != 1) {
      return {};
    }
    BOPAlgo_MakerVolume maker;
    OffsetVolumes split;
    // At least three volumes: where the faces cross in one place only (a
    // rounding's offset folding over where it vanishes) the kernel's offset
    // stands as before.
    if (!split_into_volumes(offset.occt(), maker, split) || split.volumes < 3) {
      return {};
    }
    // Faces that do not cross bound volumes that together hold what the
    // offset holds; where they cross, the offset counts the overlaps against
    // it, and the volumes count them once more. (Sizes only: not the way the
    // faces turn.)
    const double held = std::abs(closed_volume_of(as_solid(offset.occt())));
    double made = 0.0;
    for (TopExp_Explorer s(maker.Shape(), TopAbs_SOLID); s.More(); s.Next()) {
      made += std::abs(closed_volume_of(s.Current()));
    }
    const bool crosses = std::abs(made - held) > 1.0e-5 * std::max(1.0, held);
    if (crosses) {
      shell_trace("the offset's faces cross: " + std::to_string(split.volumes) + " volumes holding " +
                  std::to_string(made) + " against " + std::to_string(held) + " held by the offset");
      return crossing_error(crossing_source_faces(feature, offset, maker));
    }
    return {};
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    return {};
  }
}

void clear_cavity_stop() {
  cavity_stop_now = CavityStop();
}

const CavityStop& cavity_stop() {
  return cavity_stop_now;
}

bool kernel_measured(const std::string& what, const std::function<void()>& measure, std::string* raised) {
  try {
    // (It sets OCCT's error handler itself, util.hpp.)
    auto work = [&measure] { measure(); };
    recoverable(work);
    return true;
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& failure) {
    // (A crash OCCT's handlers turned into an exception is one too.)
    throw_if_cancelled();
    shell_trace("not measured: " + what + ": the geometry kernel raised " + typeid(failure).name() + ": " +
                failure.what());
    if (raised != nullptr) {
      *raised = failure.what();
    }
  }
  return false;
}

void check_built_wall(const char* refusal, const std::function<void()>& check) {
  std::string raised;
  if (!kernel_measured("a check of the wall", check, &raised)) {
    throw WallUnchecked(placed_error(
        refusal, std::string(refusal) + (raised.empty() ? "; it gave no message" : "; it said: " + raised)));
  }
}

namespace {

// The capture in effect (ShellTraceCapture) and its lines.
std::atomic<bool> trace_captured{false};
std::mutex trace_capture_mutex;
std::vector<std::string> trace_capture_lines;

} // namespace

ShellTraceCapture::ShellTraceCapture() {
  {
    const std::lock_guard<std::mutex> lock(trace_capture_mutex);
    trace_capture_lines.clear();
  }
  trace_captured.store(true);
}

ShellTraceCapture::~ShellTraceCapture() {
  trace_captured.store(false);
  const std::lock_guard<std::mutex> lock(trace_capture_mutex);
  trace_capture_lines.clear();
}

std::vector<std::string> ShellTraceCapture::lines() const {
  const std::lock_guard<std::mutex> lock(trace_capture_mutex);
  return trace_capture_lines;
}

namespace {

// Whether the environment has the variable.
bool in_environment(const char* name) {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, name) != 0 || value == nullptr) {
    return false;
  }
  std::free(value);
  return true;
#else
  return std::getenv(name) != nullptr;
#endif
}

// The line to the capture in effect, else to stderr when `on`.
void write_trace(const std::string& line, bool on) {
  if (trace_captured.load()) {
    const std::lock_guard<std::mutex> lock(trace_capture_mutex);
    trace_capture_lines.push_back(line);
    return;
  }
  if (on) {
    std::fprintf(stderr, "shell trace: %s\n", line.c_str());
    std::fflush(stderr);
  }
}

} // namespace

bool shell_tracing() {
  if (trace_captured.load()) {
    return true;
  }
  static const bool on = in_environment("MITCAD_SHELL_TRACE");
  return on;
}

void shell_trace(const std::string& line) { write_trace(line, shell_tracing()); }

bool step_timing() {
  static const bool on = in_environment("MITCAD_STEP_TIMES");
  return on || shell_tracing();
}

void step_trace(const std::string& line) { write_trace(line, step_timing()); }

TracedStep::TracedStep(std::string what) : m_what(std::move(what)), m_start(std::chrono::steady_clock::now()) {
  try {
    step_trace("step " + m_what + ": begins");
  } catch (...) {
    // A trace line never ends the operation.
  }
}

TracedStep::~TracedStep() {
  try {
    const std::chrono::duration<double> took = std::chrono::steady_clock::now() - m_start;
    char seconds[32];
    std::snprintf(seconds, sizeof seconds, "%.3f s", took.count());
    step_trace("step " + m_what + (m_done ? ": " : ": failed after ") + seconds);
  } catch (...) {
    // A trace line never ends the operation.
  }
}

void shell_dump(const std::string& what, const TopoDS_Shape& shape) {
  std::string folder;
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_SHELL_DUMP") == 0 && value != nullptr) {
    folder = value;
    std::free(value);
  }
#else
  if (const char* value = std::getenv("MITCAD_SHELL_DUMP")) {
    folder = value;
  }
#endif
  if (folder.empty() || shape.IsNull()) {
    return;
  }
  // Numbered within the process, under a stamp of the process's first dump,
  // so that runs writing into one folder keep their files apart.
  static const std::string stamp =
      std::to_string(std::chrono::duration_cast<std::chrono::milliseconds>(
                         std::chrono::system_clock::now().time_since_epoch())
                         .count());
  static int count = 0;
  const std::string path = folder + "/shell-" + stamp + "-" + std::to_string(++count) + "-" + what + ".brep";
  const bool written = BRepTools::Write(shape, path.c_str());
  shell_trace((written ? "wrote " : "could not write ") + path);
}

bool wall_thinner(double distance, double wall) {
  return distance < wall - std::max(kTolerance, 0.01 * wall);
}

std::string thinning_amounts(double thinnest, double shortfall) {
  int decimals = 2;
  while (decimals < 6 && std::round(shortfall * std::pow(10.0, decimals)) < 1.0) {
    ++decimals;
  }
  char amounts[96];
  std::snprintf(amounts, sizeof amounts, ": down to %.*f mm (%.*f mm less)", decimals, thinnest, decimals, shortfall);
  return amounts;
}

std::string closed_opening_error(const Shape& body, const std::set<int>& removed, double thickness,
                                 const TopoDS_Shape& wall) {
  if (!(thickness > 0.0) || removed.empty() || wall.IsNull()) {
    return std::string();
  }
  TopoDS_Compound kept;
  BRep_Builder builder;
  builder.MakeCompound(kept);
  for (int i = 0; i < body.face_count(); ++i) {
    if (removed.count(i) == 0) {
      builder.Add(kept, body.face(i));
    }
  }
  // The points a quarter of the wall inside the body; one counts where it
  // lies over a twentieth of the wall (and a micrometre) beyond the wall's
  // reach from every face kept.
  const double depth = 0.25 * thickness;
  const double reach = 1.05 * thickness + 1.0e-3;
  BRepClass3d_SolidClassifier in_body(body.occt());
  BRepClass3d_SolidClassifier in_wall(wall);
  DistanceTo to_kept(kept);
  // (mitcad#7190) A point under the removed face that lies in the wall has a
  // face of the wall over it: at the opening or before it (an inside wall
  // lies in the body), or the wall further out (an outside one). The
  // classifier follows one line from the point to the first face it meets, and
  // says "in" also where that line slips between two faces of the wall; where
  // no face of the wall is that near the opening, it is wrong and the point
  // does not count. (Unless the wall is inside out, so that every point off it
  // is in it: that is no wall.)
  const TopoDS_Compound wall_faces = face_compound(wall);
  DistanceTo to_wall(wall_faces);
  int misjudged = 0;
  std::optional<bool> inside_out;
  const auto wall_inside_out = [&] {
    if (!inside_out) {
      in_wall.PerformInfinitePoint(Precision::Confusion());
      inside_out = in_wall.State() == TopAbs_IN;
      if (*inside_out) {
        shell_trace("the wall is inside out: what lies far from the body is in it");
      }
    }
    return *inside_out;
  };
  const auto trace_volumes = [&] {
    if (shell_tracing()) {
      char line[160];
      std::snprintf(line, sizeof line, "the wall holds %.3f mm3 of the body's %.3f", solid_volume(wall),
                    solid_volume(body.occt()));
      shell_trace(line);
    }
  };
  // (MITCAD_TEST_OCCT_REFUSES="opening points out of the wall" has every
  // point taken for one in the wall, for the tests.)
  const bool all_in = refusal_asked("opening points out of the wall");
  constexpr int kSteps = 5;
  for (const int f : removed) {
    if (f < 0 || f >= body.face_count()) {
      continue;
    }
    const TopoDS_Face face = TopoDS::Face(body.face(f));
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const BRepAdaptor_Surface surface(face);
    for (int i = 0; i < kSteps; ++i) {
      for (int j = 0; j < kSteps; ++j) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (i + 0.5) / kSteps, v0 + (v1 - v0) * (j + 0.5) / kSteps);
        BRepClass_FaceClassifier on_face(face, uv, Precision::Confusion());
        if (on_face.State() != TopAbs_IN) {
          continue;
        }
        gp_Pnt point;
        gp_Vec du;
        gp_Vec dv;
        surface.D1(uv.X(), uv.Y(), point, du, dv);
        gp_Vec normal = du.Crossed(dv);
        if (normal.Magnitude() < gp::Resolution()) {
          continue;
        }
        normal.Normalize();
        if (face.Orientation() == TopAbs_REVERSED) {
          normal.Reverse();
        }
        const gp_Pnt probe = point.Translated(normal * -depth);
        in_body.Perform(probe, Precision::Confusion());
        if (in_body.State() != TopAbs_IN) {
          continue;
        }
        in_wall.Perform(probe, Precision::Confusion());
        if (in_wall.State() != TopAbs_IN && !all_in) {
          continue;
        }
        const std::optional<double> distance = to_kept.distance(probe);
        if (distance && *distance > reach) {
          const std::optional<double> over = to_wall.distance(point);
          char where[160];
          std::snprintf(where, sizeof where,
                        " at (%.3f, %.3f, %.3f), %.3f mm from the faces kept; the wall's nearest face %.3f mm from "
                        "the opening there",
                        probe.X(), probe.Y(), probe.Z(), *distance, over.value_or(-1.0));
          if (over && *over > depth + thickness + kTolerance && !wall_inside_out()) {
            ++misjudged;
            shell_trace(std::string("a point under a removed face was taken for one in the wall") + where +
                        ": it is not");
            continue;
          }
          shell_trace("a point under a removed face, beyond the wall's reach from every face kept, lies in the wall" +
                      std::string(where));
          trace_volumes();
          if (body.face_names(f).empty()) {
            return kClosedOverOpening;
          }
          const std::string opening = primary_name(body, f);
          return placed_error(kClosedOverOpening, std::string(kClosedOverOpening) + " (" + opening + ")",
                              face_places({opening}));
        }
      }
    }
  }
  if (misjudged > 0) {
    trace_volumes();
    shell_trace(std::to_string(misjudged) + " points under the removed faces taken for ones in the wall by mistake");
  }
  return std::string();
}

std::string wall_through_faces_error(const std::string& feature, const Shape& body, const std::set<int>& removed,
                                     const Shape& wall) {
  try {
    ShapeMap at_opening;
    for (const int f : removed) {
      TopExp::MapShapes(body.face(f), TopAbs_EDGE, at_opening);
    }
    const std::string inner_prefix = feature + ":offset(";
    BRep_Builder builder;
    TopoDS_Compound inner;
    builder.MakeCompound(inner);
    bool any = false;
    for (int i = 0; i < wall.face_count(); ++i) {
      const NameList& names = wall.face_names(i);
      if (std::any_of(names.begin(), names.end(),
                      [&](const std::string& name) { return name.rfind(inner_prefix, 0) == 0; })) {
        builder.Add(inner, wall.face(i));
        any = true;
      }
    }
    if (!any) {
      return std::string();
    }
    DistanceTo inside(inner);
    const double touching = 10 * kTolerance;
    int without = 0;
    int whole_faces = 0;
    int points = 0;
    std::vector<std::string> through;
    for (int f = 0; f < body.face_count(); ++f) {
      throw_if_cancelled();
      const NameList& names = body.face_names(f);
      if (removed.count(f) > 0 || names.empty() ||
          std::any_of(names.begin(), names.end(), [&](const std::string& name) {
            return !wall.find_faces(face_name(feature, "offset", name)).empty();
          })) {
        continue;
      }
      bool beside_opening = false;
      for (TopExp_Explorer e(body.face(f), TopAbs_EDGE); e.More() && !beside_opening; e.Next()) {
        beside_opening = at_opening.Contains(e.Current());
      }
      if (beside_opening) {
        continue;
      }
      // (mitcad#7190) Most lie the wall away: shown so by points of them.
      ++without;
      if (surely_apart(body.face(f), inside, touching, points)) {
        continue;
      }
      ++whole_faces;
      const std::optional<double> distance = inside.distance(body.face(f));
      if (distance && *distance <= touching) {
        through.push_back(primary_name(body, f));
      }
    }
    shell_trace("the inside of the wall against the body: " + std::to_string(without) +
                " faces without an inside of the wall away from the openings, " + std::to_string(whole_faces) +
                " of them measured face against face, and " + std::to_string(points) + " points");
    if (through.empty()) {
      return std::string();
    }
    std::sort(through.begin(), through.end());
    shell_trace("the inside of the wall runs through " + faces_phrase(through));
    return placed_error("shell failed; the inside of the wall would run through " + faces_counted(through) +
                            " of the body instead of keeping the wall's thickness from " +
                            (through.size() == 1 ? "it" : "them"),
                        "shell failed; the inside of the wall would run through " + faces_phrase(through) +
                            " of the body instead of keeping the wall's thickness from " +
                            (through.size() == 1 ? "it" : "them"),
                        face_places(through));
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    return std::string();
  }
}

std::vector<int> vanishing_in_wall(const Shape& body, const std::set<int>& removed, double thickness) {
  std::vector<int> found;
  if (!(thickness > 0.0)) {
    return found;
  }
  int kept = 0;
  for (int f = 0; f < body.face_count(); ++f) {
    throw_if_cancelled();
    if (removed.count(f) > 0) {
      continue;
    }
    ++kept;
    const TopoDS_Face& face = body.face(f);
    if (narrow(face, 0.5 * thickness) || tighter_than(face, thickness)) {
      found.push_back(f);
    }
  }
  // Every kept face so: the body is thinner than the wall everywhere, which
  // the faces do not say.
  if (static_cast<int>(found.size()) == kept) {
    found.clear();
  }
  return found;
}

bool every_inside_vanishes(const Shape& body, const std::set<int>& removed, double thickness) {
  bool any = false;
  for (int f = 0; f < body.face_count(); ++f) {
    throw_if_cancelled();
    if (removed.count(f) > 0) {
      continue;
    }
    bool closes = false;
    if (!kernel_measured("the curvature of " + primary_name(body, f),
                         [&] { closes = closes_up(body.face(f), thickness); }) ||
        !closes) {
      return false;
    }
    any = true;
  }
  return any;
}

std::vector<int> roundings_tighter_than_wall(const Shape& body, const std::set<int>& removed, double thickness) {
  std::vector<int> tight;
  for (int f = 0; f < body.face_count(); ++f) {
    throw_if_cancelled();
    bool is_tight = false;
    if (removed.count(f) == 0 &&
        kernel_measured("the curvature of " + primary_name(body, f),
                        [&] { is_tight = tighter_than(body.face(f), thickness); }) &&
        is_tight) {
      tight.push_back(f);
    }
  }
  return tight;
}

} // namespace mitcad::geometry::detail
