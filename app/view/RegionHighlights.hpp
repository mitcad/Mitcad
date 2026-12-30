// SPDX-License-Identifier: MIT
#pragma once

#include "framework/Selection.hpp"

#include <cstddef>
#include <utility>
#include <vector>

#include <QColor>
#include <TopoDS_Shape.hxx>

namespace mitcad {

// A picked region's highlight as OcctViewer draws it while an input takes
// profiles: what its drawing reads of it, and nothing of any body.
struct RegionHighlight {
  SelectionItem item;
  TopoDS_Shape shape;
  QColor line;
  QColor fill;
  bool pickable = true;
  // Drawn as a selected region is; a light tint, a hover's look, input lines
  // and a region inspected through what hides it are not, and are not kept.
  bool plain = true;

  bool sameDrawing(const RegionHighlight& other) const {
    return plain && other.plain && item == other.item && shape.IsEqual(other.shape) && line == other.line &&
           fill == other.fill && pickable == other.pickable;
  }
};

// The view's own part of their look.
struct RegionHighlightLook {
  // An input takes profiles: they lie in the regions' layer, through the
  // bodies, without copies. Outside it none is kept: their copies through
  // the bodies are drawn for them then.
  bool profilesFirst = false;
  double reflectance = 1.0; // the lit fill's (OcctViewer::m_selectionFillReflectance)
  double boundaryWidth = 0.0;

  // As they were computed: a width or a light set anew to the same value is
  // the same number.
  bool operator==(const RegionHighlightLook& other) const {
    return profilesFirst == other.profilesFirst && !(reflectance < other.reflectance) &&
           !(other.reflectance < reflectance) && !(boundaryWidth < other.boundaryWidth) &&
           !(other.boundaryWidth < boundaryWidth);
  }
};

// The regions' highlights drawn, in the order they were drawn, so that those
// a new list has again stay as they are (mitcad#6402). A command with a dense
// sketch's 271 regions picked gives its list anew after every accepted
// preview, and a face picked beside them has the whole list drawn again when
// the body under it changed; each drew all 272, 1.6 to 2.6 s on the window's
// thread. `Drawn` is what the view drew (an object's handle).
//
// Only the first ones, up to the first that differs, are kept: what is drawn
// after them is then drawn after them as before, so the regions' order in
// their layer is the one a whole redraw gives.
template <class Drawn>
class RegionHighlights {
public:
  // How many of the first regions of `next` stay as they are drawn, with
  // `look` now. `drawn`: how many regions' highlights the view has in their
  // layer; with others than those noted here none is kept.
  std::size_t same(const std::vector<RegionHighlight>& next, const RegionHighlightLook& look,
                   std::size_t drawn) const {
    if (!look.profilesFirst || !(look == m_look) || drawn != m_entries.size()) {
      return 0;
    }
    std::size_t count = 0;
    while (count < next.size() && count < m_entries.size() && m_entries[count].first.sameDrawing(next[count])) {
      ++count;
    }
    return count;
  }

  // Drops those after the first `count`.
  void keepFirst(std::size_t count) {
    if (count < m_entries.size()) {
      m_entries.erase(m_entries.begin() + static_cast<std::ptrdiff_t>(count), m_entries.end());
    }
  }

  // One drawn after the others.
  void add(const RegionHighlight& highlight, const RegionHighlightLook& look, const Drawn& drawn) {
    if (!(look == m_look)) {
      m_entries.clear();
      m_look = look;
    }
    m_entries.emplace_back(highlight, drawn);
  }

  void clear() { m_entries.clear(); }
  std::size_t size() const { return m_entries.size(); }
  const Drawn& drawn(std::size_t at) const { return m_entries[at].second; }
  // What one was drawn from, and the view's part of their look.
  const RegionHighlight& highlight(std::size_t at) const { return m_entries[at].first; }
  const RegionHighlightLook& look() const { return m_look; }

private:
  std::vector<std::pair<RegionHighlight, Drawn>> m_entries;
  RegionHighlightLook m_look;
};

} // namespace mitcad
