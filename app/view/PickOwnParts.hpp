// SPDX-License-Identifier: MIT
#pragma once

// Which of a displayed object's pickable parts are one owner's (a face's
// triangles, an edge's polyline; mitcad#5877). The rule that puts the surface
// actually under the cursor first (EdgeFirstSelector::nearestOnRayFirst in
// PickContext.cpp) tries each surface found there again and so asks for the
// parts of one owner after the other, and each time it went through every
// part of the object: over a bearing a few pixels wide, hundreds of faces
// times the thousand faces, edges and vertices of their body.
//
// The first askings of an object still go through its parts, as a pick in an
// open place asks for one or two owners and is done; from the next one on
// the parts are sorted by their owner once, and an owner's are found there.
// Cleared as a pick's hits are ordered anew, like PickAnswers: a part's
// place in its object may change between two picks.
//
// Plain C++, for app.unit.

#include <cstddef>
#include <unordered_map>
#include <vector>

namespace mitcad {

template <class Object, class Owner>
class PickOwnParts {
public:
  // The askings of an object that go through its parts.
  static constexpr int kScans = 2;

  // Calls `visit(i)` for the object's parts i of 0 to `count` - 1 whose
  // `ownerOf(i)` is `owner`, in their order, until it returns false. A part
  // `ownerOf` gives no owner for is nobody's.
  template <class OwnerOf, class Visit>
  void each(const Object* object, const Owner* owner, int count, OwnerOf&& ownerOf, Visit&& visit) {
    if (owner == nullptr) {
      return;
    }
    Known& known = m_known[object];
    if (known.asked < kScans) {
      ++known.asked;
      for (int i = 0; i < count; ++i) {
        ++m_looked;
        if (ownerOf(i) == owner && !visit(i)) {
          return;
        }
      }
      return;
    }
    if (!known.sorted) {
      known.sorted = true;
      for (int i = 0; i < count; ++i) {
        ++m_looked;
        if (const Owner* const of = ownerOf(i); of != nullptr) {
          known.parts[of].push_back(i);
        }
      }
    }
    const auto own = known.parts.find(owner);
    if (own == known.parts.end()) {
      return;
    }
    for (const int i : own->second) {
      if (!visit(i)) {
        return;
      }
    }
  }

  void clear() {
    m_known.clear();
    m_looked = 0;
  }

  // How many parts were looked at since clear().
  std::size_t looked() const { return m_looked; }

private:
  struct Known {
    int asked = 0;
    bool sorted = false;
    std::unordered_map<const Owner*, std::vector<int>> parts;
  };
  std::unordered_map<const Object*, Known> m_known;
  std::size_t m_looked = 0;
};

} // namespace mitcad
