// SPDX-License-Identifier: MIT
#include "mitcad/analysis/interference.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <BOPAlgo_Builder.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "convert.hpp"
#include "shared_room.hpp"

namespace mitcad::analysis {

namespace {

// A check stopped by its range's user break (mitcad#2540).
[[noreturn]] void stopped() {
  throw Error("the interference check was cancelled");
}

// How far inside both bodies a point must lie before it shows that they
// overlap (mitcad#6097), mm; more where their faces are given less exactly.
// Bodies made to touch along curved faces dip into each other by about a
// micrometre: a fillet weld's legs are laid on a pipe in straight steps of
// a quarter of the leg, 0.001 mm under a pipe 140 mm across for a 3 mm leg.
constexpr double kInsideBoth = 2.0e-3;

double inside_both(const TopoDS_Shape& a, const TopoDS_Shape& b, double fuzzy) {
  return std::max(kInsideBoth,
                  2.0 * (BRep_Tool::MaxTolerance(a, TopAbs_FACE) + BRep_Tool::MaxTolerance(b, TopAbs_FACE) + fuzzy));
}

} // namespace

InterferenceCheck check_interferences(const std::vector<TopoDS_Shape>& bodies, const InterferenceOptions& options,
                                      const Message_ProgressRange& range) {
  std::vector<TopoDS_Shape> solids;
  std::vector<Bnd_Box> boxes;
  for (const TopoDS_Shape& body : bodies) {
    if (body.IsNull()) {
      throw Error("cannot check a null shape for interference");
    }
    solids.push_back(oriented_solids(body));
    Bnd_Box box;
    BRepBndLib::Add(solids.back(), box);
    boxes.push_back(box);
  }

  // The bodies' classifiers, kept for all their pairs.
  std::vector<detail::PointsInside> inside;
  std::vector<bool> meshes;
  inside.reserve(solids.size());
  meshes.reserve(solids.size());
  for (const TopoDS_Shape& body : solids) {
    inside.emplace_back(body);
    meshes.push_back(detail::has_mesh_faces(body));
  }

  InterferenceCheck result;
  // One step per body, its pairs with the bodies after it inside: a
  // cancel stops the check between two pairs and inside a pair's boolean.
  Message_ProgressScope all(range, "Interference", static_cast<double>(solids.size() > 0 ? solids.size() : 1));
  for (std::size_t i = 0; i < solids.size(); ++i) {
    const Message_ProgressRange row = all.Next();
    if (!TopExp_Explorer(solids[i], TopAbs_SOLID).More()) {
      continue;
    }
    Message_ProgressScope pairs(row, "Interference pairs", static_cast<double>(solids.size() - i));
    for (std::size_t j = i + 1; j < solids.size(); ++j) {
      if (pairs.UserBreak()) {
        stopped();
      }
      const Message_ProgressRange pair = pairs.Next();
      if (boxes[i].IsOut(boxes[j]) || !TopExp_Explorer(solids[j], TopAbs_SOLID).More()) {
        continue;
      }
      BRepAlgoAPI_Common common;
      NCollection_List<TopoDS_Shape> object;
      NCollection_List<TopoDS_Shape> tool;
      object.Append(solids[i]);
      tool.Append(solids[j]);
      common.SetArguments(object);
      common.SetTools(tool);
      // The model's bodies, which other results share, stay as they are.
      common.SetNonDestructive(true);
      // On all cores, as the model's booleans: a slab whose rim a sketch's
      // lines split into 80 faces against a helical stringer on its
      // cylinder took 2 s on one, and the 42 bodies of a spiral stair
      // 36 s (mitcad#400).
      common.SetRunParallel(true);
      if (options.fuzzy > 0.0) {
        common.SetFuzzyValue(options.fuzzy);
      }
      // The pair's common volume; none when it could not be computed, which
      // is told apart from no overlap, and the pairs after it are still
      // checked (mitcad#6392).
      std::optional<double> volume;
      try {
        common.Build(pair);
        if (!pairs.UserBreak() && common.IsDone() && !common.HasErrors()) {
          volume = volume_properties(common.Shape()).Mass();
          // An empty result is not trusted alone (mitcad#6097: a ring joined
          // with a collar and a pin wider than its eye had one, without an
          // error): a point inside both bodies tells that they overlap, and
          // the check says so instead of answering that they do not.
          if ((!TopExp_Explorer(common.Shape(), TopAbs_SOLID).More() || *volume <= 0.0) && !meshes[i] &&
              !meshes[j] && common.Builder() != nullptr) {
            const std::function<bool()> stop = [&pairs] { return pairs.UserBreak(); };
            if (detail::share_room({solids[i], boxes[i], inside[i]}, {solids[j], boxes[j], inside[j]},
                                   *common.Builder(), inside_both(solids[i], solids[j], options.fuzzy), stop)) {
              volume.reset();
            }
          }
        }
      } catch (const Standard_OutOfMemory&) {
        throw;
      } catch (const Standard_Failure&) {
        volume.reset();
      }
      if (pairs.UserBreak()) {
        stopped();
      }
      if (!volume) {
        result.uncomputed.emplace_back(i, j);
        continue;
      }
      if (*volume > options.min_volume) {
        Interference overlap;
        overlap.first = i;
        overlap.second = j;
        overlap.volume = *volume;
        if (options.keep_shapes) {
          overlap.common = common.Shape();
        }
        result.pairs.push_back(overlap);
      }
    }
  }
  return result;
}

std::vector<Interference> interferences(const std::vector<TopoDS_Shape>& bodies,
                                        const InterferenceOptions& options, const Message_ProgressRange& range) {
  InterferenceCheck check = check_interferences(bodies, options, range);
  if (!check.uncomputed.empty()) {
    throw Error("the overlap of two of the bodies could not be computed");
  }
  return std::move(check.pairs);
}

namespace {

// The largest tolerance an overlap may have for its rings to be taken off
// it, mm.
constexpr double kMostInexact = 1.0e-3;

// How far a ring's walls lie past the overlap's own, beyond what the
// tolerances of the two can bridge, mm: the boolean then meets none of them.
constexpr double kPastTolerance = 1.0e-6;

double largest_tolerance(const TopoDS_Shape& shape) {
  return std::max({Precision::Confusion(), BRep_Tool::MaxTolerance(shape, TopAbs_VERTEX),
                   BRep_Tool::MaxTolerance(shape, TopAbs_EDGE), BRep_Tool::MaxTolerance(shape, TopAbs_FACE)});
}

// The ring's solid, larger by `pad` to all sides: its section turned about
// its axis.
TopoDS_Shape ring_solid(const Ring& ring, double pad) {
  const gp_XYZ along(ring.axis.x, ring.axis.y, ring.axis.z);
  if (!(along.Modulus() > gp::Resolution()) || !(ring.length > 0.0) || !(ring.inner >= 0.0) ||
      !(ring.outer > ring.inner)) {
    throw Error("a ring without room cannot be taken off an overlap");
  }
  const gp_Ax2 frame(detail::pnt(ring.origin), gp_Dir(along));
  const double inner = std::max(0.0, ring.inner - pad);
  const double outer = ring.outer + pad;
  const auto at = [&frame](double radius, double height) {
    return frame.Location().Translated(gp_Vec(frame.XDirection()) * radius + gp_Vec(frame.Direction()) * height);
  };
  BRepBuilderAPI_MakePolygon outline(at(inner, -pad), at(outer, -pad), at(outer, ring.length + pad),
                                     at(inner, ring.length + pad), true);
  if (!outline.IsDone()) {
    throw Error("the ring of a thread could not be made");
  }
  BRepBuilderAPI_MakeFace section(outline.Wire(), true);
  if (!section.IsDone()) {
    throw Error("the ring of a thread could not be made");
  }
  BRepPrimAPI_MakeRevol turned(section.Face(), gp_Ax1(frame.Location(), frame.Direction()));
  if (!turned.IsDone()) {
    throw Error("the ring of a thread could not be made");
  }
  return oriented_solids(turned.Shape());
}

} // namespace

WithoutRings without_rings(const TopoDS_Shape& overlap, const std::vector<Ring>& rings,
                           const Message_ProgressRange& range) {
  if (overlap.IsNull()) {
    throw Error("cannot take rings off a null shape");
  }
  const double volume = volume_properties(overlap).Mass();
  if (rings.empty()) {
    return {0.0, volume, overlap};
  }
  const double tolerance = largest_tolerance(overlap);
  if (tolerance > kMostInexact) {
    throw Error("the overlap is too inexact to take the threads off it");
  }
  NCollection_List<TopoDS_Shape> object;
  NCollection_List<TopoDS_Shape> tools;
  object.Append(overlap);
  for (const Ring& ring : rings) {
    tools.Append(ring_solid(ring, 2.0 * tolerance + kPastTolerance));
  }
  Message_ProgressScope both(range, "Thread rings", 2.0);
  const auto run = [&](BRepAlgoAPI_BooleanOperation& operation) {
    operation.SetArguments(object);
    operation.SetTools(tools);
    operation.SetNonDestructive(true);
    operation.SetRunParallel(true);
    operation.Build(both.Next());
    if (both.UserBreak()) {
      stopped();
    }
    if (!operation.IsDone() || operation.HasErrors()) {
      throw Error("the threads could not be taken off the overlap");
    }
    return operation.Shape();
  };
  BRepAlgoAPI_Cut cut;
  BRepAlgoAPI_Common common;
  WithoutRings result;
  result.shape = run(cut);
  result.remaining = std::max(0.0, volume_properties(result.shape).Mass());
  result.excused = std::max(0.0, volume_properties(run(common)).Mass());
  // Both booleans must tell the same split.
  if (std::abs(result.remaining + result.excused - volume) > 1.0e-4 + 1.0e-6 * volume) {
    throw Error("the overlap without the threads does not add up");
  }
  return result;
}

} // namespace mitcad::analysis
