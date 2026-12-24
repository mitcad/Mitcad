// SPDX-License-Identifier: MIT
#include "mitcad/analysis/interference.hpp"

#include <algorithm>
#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <BOPAlgo_Builder.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepBndLib.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_List.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>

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

} // namespace mitcad::analysis
