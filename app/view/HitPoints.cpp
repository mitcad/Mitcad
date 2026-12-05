// SPDX-License-Identifier: MIT
#include "view/HitPoints.hpp"

namespace mitcad {

bool fillHitPoint(Selection& selection, const SelectionItem& hit) {
  if (!hit.isValid() || !hit.at) {
    return false;
  }
  bool filled = false;
  for (SelectionItem& item : selection) {
    if (item == hit && !item.at) {
      item.at = hit.at;
      filled = true;
    }
  }
  return filled;
}

bool moveHitPoint(Selection& entries, const SelectionItem& picked) {
  if (!picked.isValid() || !picked.at) {
    return false;
  }
  bool moved = false;
  for (SelectionItem& item : entries) {
    if (item == picked && item.at != picked.at) {
      item.at = picked.at;
      moved = true;
    }
  }
  return moved;
}

} // namespace mitcad
