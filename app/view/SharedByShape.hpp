// SPDX-License-Identifier: MIT
#pragma once

// What the view makes once for a body's shape and shares with the body's
// other places: the detached copies of its edges (ViewEdges, mitcad#1633)
// and a mesh body's display copy (MeshShading, mitcad#2795). Found by the
// shape's data (its TShape), not by a walk over every body shown
// (mitcad#4664): each body drawn looked through all the others, so showing
// a design of about 12,600 bodies, each in a component's occurrence, went
// through about 80 million of them and took most of the open's view time.
//
// `T` has `const TopoDS_Shape& source() const`, the shape it was made for.
// The index keeps no object alive: an object no body keeps any more is not
// found again, and its place is let go at the next look at its shape's data
// or at the next sweep, which add() makes when the places stored have grown
// to twice what the last sweep left.

#include <algorithm>
#include <cstddef>
#include <memory>
#include <unordered_map>
#include <utility>
#include <vector>

#include <TopoDS_Shape.hxx>
#include <TopoDS_TShape.hxx>

namespace mitcad {

template <class T>
class SharedByShape {
public:
  struct Found {
    // Made for the shape itself, where it is (IsSame): shared as it is.
    std::shared_ptr<const T> same;
    // Made for the same data at another place (IsPartner), when there is
    // no `same`: what a new one for the shape can take its copies from.
    std::shared_ptr<const T> partner;
  };

  // The objects still kept by someone that were made for `shape`'s data.
  Found find(const TopoDS_Shape& shape) {
    Found found;
    if (shape.IsNull()) {
      return found;
    }
    const auto bucket = m_byData.find(shape.TShape().get());
    if (bucket == m_byData.end()) {
      return found;
    }
    std::vector<std::weak_ptr<const T>>& made = bucket->second;
    std::size_t kept = 0;
    for (std::size_t i = 0; i < made.size(); ++i) {
      const std::shared_ptr<const T> alive = made[i].lock();
      if (!alive) {
        continue; // let go
      }
      if (kept != i) {
        made[kept] = std::move(made[i]);
      }
      ++kept;
      // A live object keeps its shape's data, so nothing else can have
      // the data's address; checked all the same.
      if (!found.same && alive->source().IsSame(shape)) {
        found.same = alive;
      } else if (!found.partner && alive->source().IsPartner(shape)) {
        found.partner = alive;
      }
    }
    m_stored -= made.size() - kept;
    made.resize(kept);
    if (made.empty()) {
      m_byData.erase(bucket);
    }
    if (found.same) {
      found.partner.reset();
    }
    return found;
  }

  // An object just made, to be found for its shape's data.
  void add(const std::shared_ptr<const T>& made) {
    if (!made || made->source().IsNull()) {
      return;
    }
    m_byData[made->source().TShape().get()].push_back(made);
    ++m_stored;
    if (m_stored > m_sweepAt) {
      sweep();
    }
  }

  // The places stored, of live objects and of those not yet let go.
  std::size_t stored() const { return m_stored; }

private:
  static constexpr std::size_t kFirstSweep = 256;

  void sweep() {
    m_stored = 0;
    for (auto bucket = m_byData.begin(); bucket != m_byData.end();) {
      std::vector<std::weak_ptr<const T>>& made = bucket->second;
      made.erase(std::remove_if(made.begin(), made.end(),
                                [](const std::weak_ptr<const T>& place) { return place.expired(); }),
                 made.end());
      if (made.empty()) {
        bucket = m_byData.erase(bucket);
      } else {
        m_stored += made.size();
        ++bucket;
      }
    }
    m_sweepAt = std::max(kFirstSweep, 2 * m_stored);
  }

  std::unordered_map<const TopoDS_TShape*, std::vector<std::weak_ptr<const T>>> m_byData;
  std::size_t m_stored = 0;
  std::size_t m_sweepAt = kFirstSweep;
};

} // namespace mitcad
