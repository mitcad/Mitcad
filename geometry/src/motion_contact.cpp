// SPDX-License-Identifier: MIT
#include "mitcad/geometry/motion_contact.hpp"

#include <algorithm>
#include <cstddef>
#include <list>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <utility>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Shape.hxx>

#include "mitcad/analysis/common.hpp"
#include "mitcad/geometry/cancel.hpp"

#include "util.hpp"

namespace mitcad::geometry {

namespace {

// A body's solids, oriented, and its box, both in its own coordinates.
struct Prepared {
  TopoDS_Shape solids;
  Bnd_Box box;
  bool has_solid = false;
};

// The bodies prepared last (mitcad#3048): a drag asks for the same bodies
// at every sample of every mouse move and at the release, so their solids
// and boxes are made once for the drag, not once per call. A body is known
// by its shape (the same TShape, location and orientation); an entry keeps
// that shape, so that its TShape cannot be freed and given to another body
// while the entry lives. The least recently asked goes first.
constexpr std::size_t kPreparedKept = 16;

struct PreparedCache {
  std::mutex mutex;
  std::list<std::pair<TopoDS_Shape, std::shared_ptr<const Prepared>>> entries; // the latest first
};

PreparedCache& prepared_cache() {
  // Never destroyed: the shapes it keeps would outlive OCCT's own statics
  // at the process's end.
  static PreparedCache* cache = new PreparedCache();
  return *cache;
}

std::shared_ptr<const Prepared> prepared_body(const TopoDS_Shape& shape) {
  PreparedCache& cache = prepared_cache();
  {
    const std::lock_guard<std::mutex> lock(cache.mutex);
    for (auto it = cache.entries.begin(); it != cache.entries.end(); ++it) {
      if (it->first.IsEqual(shape)) {
        cache.entries.splice(cache.entries.begin(), cache.entries, it);
        return cache.entries.front().second;
      }
    }
  }
  auto made = std::make_shared<Prepared>();
  made->solids = analysis::oriented_solids(shape);
  made->has_solid = TopExp_Explorer(made->solids, TopAbs_SOLID).More();
  if (made->has_solid) {
    BRepBndLib::Add(made->solids, made->box);
  }
  const std::lock_guard<std::mutex> lock(cache.mutex);
  cache.entries.emplace_front(shape, made);
  if (cache.entries.size() > kPreparedKept) {
    cache.entries.pop_back();
  }
  return made;
}

} // namespace

std::vector<double> overlap_volumes(const std::vector<PlacedPair>& pairs, double tolerance) {
  std::vector<double> volumes;
  volumes.reserve(pairs.size());
  for (const PlacedPair& pair : pairs) {
    if (pair.a == nullptr || pair.b == nullptr) {
      throw std::runtime_error("overlap of bodies: a body is missing");
    }
    // A cancel of the job stops between the pairs and inside the boolean.
    throw_if_cancelled();
    const std::shared_ptr<const Prepared> a = prepared_body(pair.a->occt());
    const std::shared_ptr<const Prepared> b = prepared_body(pair.b->occt());
    if (!a->has_solid || !b->has_solid) {
      volumes.push_back(0.0);
      continue;
    }
    Bnd_Box box_a = a->box.Transformed(pair.a_placement);
    Bnd_Box box_b = b->box.Transformed(pair.b_placement);
    box_a.Enlarge(tolerance);
    if (box_a.IsOut(box_b)) {
      volumes.push_back(0.0);
      continue;
    }
    NCollection_List<TopoDS_Shape> object;
    NCollection_List<TopoDS_Shape> tool;
    object.Append(a->solids.Moved(TopLoc_Location(pair.a_placement)));
    tool.Append(b->solids.Moved(TopLoc_Location(pair.b_placement)));
    BRepAlgoAPI_Common common;
    common.SetArguments(object);
    common.SetTools(tool);
    // The model's bodies, which other results share, stay as they are.
    common.SetNonDestructive(true);
    common.SetRunParallel(true);
    if (tolerance > 0.0) {
      common.SetFuzzyValue(tolerance);
    }
    // In a progress range whose user break is the job's cancel (cancel.hpp):
    // a long common of two detailed bodies stops when the user cancels.
    detail::build(common);
    if (!common.IsDone() || common.HasErrors()) {
      throw std::runtime_error("the overlap of two bodies could not be computed");
    }
    const GProp_GProps props = analysis::volume_properties(common.Shape());
    volumes.push_back(std::max(0.0, props.Mass()));
  }
  return volumes;
}

} // namespace mitcad::geometry
