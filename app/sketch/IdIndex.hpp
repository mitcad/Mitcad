// SPDX-License-Identifier: MIT
#pragma once

// Where each id of a list of sketch items is (mitcad#4966, GitHub
// mitcad/Mitcad#1285): SketchModel::point() and curve() went through the
// whole list, and sketch mode's symbols, its list of steps and the view's
// projected-entity filter asked them once per entity, which took the
// square of an inserted drawing's tens of thousands of points and curves
// on every paint. Plain Qt Core.

#include <algorithm>
#include <cstddef>
#include <vector>

#include <QHash>
#include <QString>

namespace mitcad::sketch {

// The index of one list (findById): made at the first lookup after it was
// reset or after the list grew, shrank or moved to other storage (adding
// at its end, as the tools' previews do, or a copy of the model); reset it
// when the list is filled again in the same storage (SketchModel::load).
struct IdIndex {
  const void* data = nullptr;
  std::size_t size = 0;
  QHash<QString, std::size_t> positions;
};

// Lists shorter than this are gone through, without an index.
constexpr std::size_t kIdIndexFrom = 64;

// The item of `items` whose `id` is `id` (the first, for an id used
// twice), or null; by `index` for a long list. An item the index no longer
// finds where it says (its id changed in place) is looked up by going
// through the list.
template <typename Item>
const Item* findById(const std::vector<Item>& items, IdIndex& index, const QString& id) {
  const auto scan = [&items, &id]() -> const Item* {
    const auto found = std::find_if(items.begin(), items.end(), [&id](const Item& item) { return item.id == id; });
    return found == items.end() ? nullptr : &*found;
  };
  if (items.size() < kIdIndexFrom) {
    return scan();
  }
  if (index.data != static_cast<const void*>(items.data()) || index.size != items.size()) {
    index.positions.clear();
    index.positions.reserve(static_cast<int>(items.size()));
    for (std::size_t i = 0; i < items.size(); ++i) {
      if (!index.positions.contains(items[i].id)) {
        index.positions.insert(items[i].id, i);
      }
    }
    index.data = items.data();
    index.size = items.size();
  }
  const auto found = index.positions.constFind(id);
  if (found == index.positions.cend()) {
    return nullptr;
  }
  if (*found < items.size() && items[*found].id == id) {
    return &items[*found];
  }
  return scan();
}

} // namespace mitcad::sketch
