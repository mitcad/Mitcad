// SPDX-License-Identifier: MIT
#pragma once

// The cells chosen on a baseplate grid in Place Component (mitcad#3997,
// several cells at once; app/COMMANDS-2.md, Place Component): each chosen
// placement by the first cell of its footprint, as the model counts cells
// (from 0, `x` along the grid's x, `y` along its y). A click toggles a
// placement, a drag over a block of cells and Fill Free Cells add the free
// ones that fit, in rows from the first cell, and the problems among them
// are told before Place. Plain C++ and Qt Core, no window: tests/grid_cells.cpp.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdlib>
#include <functional>
#include <optional>
#include <unordered_map>
#include <vector>

#include <QString>
#include <QStringList>

namespace mitcad::gridcells {

// A cell of a grid (or a footprint's size in cells), from 0.
struct Cell {
  int x = 0;
  int y = 0;
  friend bool operator==(const Cell& a, const Cell& b) { return a.x == b.x && a.y == b.y; }
  friend bool operator!=(const Cell& a, const Cell& b) { return !(a == b); }
  // By rows: y first, then x.
  friend bool operator<(const Cell& a, const Cell& b) { return a.y != b.y ? a.y < b.y : a.x < b.x; }
};

// A point on the grid's plane, in mm from the grid's origin along its x and y.
struct Point {
  double x = 0.0;
  double y = 0.0;
};

// Grids larger than this many cells are not filled or checked cell by cell
// (the model allows 10000 × 10000; a baseplate has tens).
inline constexpr long long kMostCells = 1000000;

// Whether `cell` lies in the block of `size` cells from `first`.
inline bool inBlock(Cell first, Cell size, Cell cell) {
  return cell.x >= first.x && cell.x < first.x + size.x && cell.y >= first.y && cell.y < first.y + size.y;
}

// Whether the block of `size` cells from `first` lies on a grid of `cells`.
inline bool onGrid(Cell first, Cell size, Cell cells) {
  return first.x >= 0 && first.y >= 0 && size.x >= 1 && size.y >= 1 && first.x + size.x <= cells.x &&
         first.y + size.y <= cells.y;
}

// The cells of the block of `size` cells from `first`.
inline std::vector<Cell> block(Cell first, Cell size) {
  std::vector<Cell> out;
  for (int y = first.y; y < first.y + size.y; ++y) {
    for (int x = first.x; x < first.x + size.x; ++x) {
      out.push_back({x, y});
    }
  }
  return out;
}

// The cell under a point of the grid's plane, kept on the grid.
inline Cell cellUnder(Point at, Point pitch, Cell cells) {
  const auto one = [](double along, double step, int count) {
    if (!(step > 0.0) || count < 1) {
      return 0;
    }
    const double cell = std::floor(along / step);
    return static_cast<int>(std::clamp(cell, 0.0, static_cast<double>(count - 1)));
  };
  return {one(at.x, pitch.x, cells.x), one(at.y, pitch.y, cells.y)};
}

// The first cell of a footprint of `size` cells centred at a point of the
// grid's plane, kept on the grid, as the model takes it.
inline Cell firstCellAt(Point at, Point pitch, Cell size, Cell cells) {
  const auto one = [](double along, double step, int count, int wide) {
    if (!(step > 0.0)) {
      return 0;
    }
    const long cell = std::lround(along / step - wide / 2.0);
    return static_cast<int>(std::clamp<long>(cell, 0, std::max(0, count - wide)));
  };
  return {one(at.x, pitch.x, cells.x, size.x), one(at.y, pitch.y, cells.y, size.y)};
}

// The middle of the block of `size` cells from `first` on the grid's
// plane: where a placement on those cells is aimed.
inline Point blockMiddle(Cell first, Cell size, Point pitch) {
  return {(first.x + size.x / 2.0) * pitch.x, (first.y + size.y / 2.0) * pitch.y};
}

// A click on the grid: `under` is the cell under it, `first` the first
// cell of the footprint the model centres there. A chosen placement whose
// cells hold `under` is taken out; else `first` is added. True when added.
inline bool toggle(std::vector<Cell>& chosen, Cell size, Cell under, Cell first) {
  for (std::size_t i = 0; i < chosen.size(); ++i) {
    if (inBlock(chosen[i], size, under)) {
      chosen.erase(chosen.begin() + static_cast<std::ptrdiff_t>(i));
      return false;
    }
  }
  chosen.push_back(first);
  return true;
}

// What keeps the chosen placements from being placed, each by its first
// cell: placements whose cells overlap another's, that cover a taken cell,
// that do not lie on the grid (a footprint turned or grown since).
struct Problems {
  std::vector<Cell> overlapping;
  std::vector<Cell> onTaken;
  std::vector<Cell> outside;
  bool empty() const { return overlapping.empty() && onTaken.empty() && outside.empty(); }
};

namespace detail {
// Cells of a grid (at most 10000 each way) as one number.
inline long long key(Cell cell) { return static_cast<long long>(cell.y) * 100003LL + cell.x; }
} // namespace detail

inline Problems problemsOf(const std::vector<Cell>& chosen, Cell size, Cell cells, const std::vector<Cell>& taken) {
  Problems problems;
  std::unordered_map<long long, int> count;
  std::unordered_map<long long, bool> isTaken;
  for (const Cell& cell : taken) {
    isTaken[detail::key(cell)] = true;
  }
  for (const Cell& first : chosen) {
    if (!onGrid(first, size, cells)) {
      continue;
    }
    for (const Cell& cell : block(first, size)) {
      ++count[detail::key(cell)];
    }
  }
  for (const Cell& first : chosen) {
    if (!onGrid(first, size, cells)) {
      problems.outside.push_back(first);
      continue;
    }
    bool overlaps = false;
    bool covers = false;
    for (const Cell& cell : block(first, size)) {
      overlaps = overlaps || count[detail::key(cell)] > 1;
      covers = covers || isTaken.count(detail::key(cell)) > 0;
    }
    if (overlaps) {
      problems.overlapping.push_back(first);
    }
    if (covers) {
      problems.onTaken.push_back(first);
    }
  }
  return problems;
}

// Adds to `chosen` every placement of `size` cells that lies on the grid,
// whose cells `allowed` all takes and are free (not taken, not in a chosen
// placement), in rows from the first cell (y, then x), each beside the ones
// before it; returns those added. Nothing on a grid over kMostCells.
inline std::vector<Cell> pack(std::vector<Cell>& chosen, Cell size, Cell cells, const std::vector<Cell>& taken,
                              const std::function<bool(Cell)>& allowed) {
  std::vector<Cell> added;
  if (size.x < 1 || size.y < 1 || cells.x < 1 || cells.y < 1 ||
      static_cast<long long>(cells.x) * cells.y > kMostCells) {
    return added;
  }
  std::vector<char> used(static_cast<std::size_t>(cells.x) * static_cast<std::size_t>(cells.y), 0);
  const auto at = [&cells](Cell cell) {
    return static_cast<std::size_t>(cell.y) * static_cast<std::size_t>(cells.x) + static_cast<std::size_t>(cell.x);
  };
  const auto inside = [&cells](Cell cell) {
    return cell.x >= 0 && cell.y >= 0 && cell.x < cells.x && cell.y < cells.y;
  };
  for (const Cell& cell : taken) {
    if (inside(cell)) {
      used[at(cell)] = 1;
    }
  }
  for (const Cell& first : chosen) {
    for (const Cell& cell : block(first, size)) {
      if (inside(cell)) {
        used[at(cell)] = 1;
      }
    }
  }
  for (int y = 0; y + size.y <= cells.y; ++y) {
    for (int x = 0; x + size.x <= cells.x; ++x) {
      const std::vector<Cell> cellsOf = block({x, y}, size);
      const bool fits = std::all_of(cellsOf.begin(), cellsOf.end(), [&](const Cell& cell) {
        return !used[at(cell)] && (!allowed || allowed(cell));
      });
      if (!fits) {
        continue;
      }
      for (const Cell& cell : cellsOf) {
        used[at(cell)] = 1;
      }
      chosen.push_back({x, y});
      added.push_back({x, y});
    }
  }
  return added;
}

// The cell under a point of the grid's plane, none when the point lies off
// the grid (a drag's press must be on it, mitcad#3997).
inline std::optional<Cell> cellOn(Point at, Point pitch, Cell cells) {
  if (!(pitch.x > 0.0) || !(pitch.y > 0.0) || cells.x < 1 || cells.y < 1 || !(at.x >= 0.0) || !(at.y >= 0.0) ||
      !(at.x <= pitch.x * cells.x) || !(at.y <= pitch.y * cells.y)) {
    return std::nullopt;
  }
  return cellUnder(at, pitch, cells);
}

// A block of cells: its first cell and its size, in cells.
struct Block {
  Cell first;
  Cell size{1, 1};
  friend bool operator==(const Block& a, const Block& b) { return a.first == b.first && a.size == b.size; }
  friend bool operator!=(const Block& a, const Block& b) { return !(a == b); }
};

// The block of cells a drag on the grid holds (mitcad#3997): every cell
// between `a` (under the press) and `b` (under the pointer), both included,
// along the grid's x and y, whichever corner either is.
inline Block between(Cell a, Cell b) {
  return {{std::min(a.x, b.x), std::min(a.y, b.y)}, {std::abs(a.x - b.x) + 1, std::abs(a.y - b.y) + 1}};
}

// What a drag over the block `area` chooses (mitcad#3997): the placements of `size`
// cells that lie in the block on free cells (not taken, in no chosen
// placement), in rows from its first cell, as pack adds them; and the cells
// of the block that none of them covers, where the footprint cannot go (a
// taken cell, a chosen placement's, too few free cells beside it).
struct BlockFill {
  std::vector<Cell> added;
  std::vector<Cell> refused;
};

inline BlockFill fillBlock(std::vector<Cell> chosen, Cell size, Cell cells, const std::vector<Cell>& taken,
                           Block area) {
  BlockFill fill;
  fill.added = pack(chosen, size, cells, taken, [area](Cell cell) { return inBlock(area.first, area.size, cell); });
  for (const Cell& cell : block(area.first, area.size)) {
    const bool covered = std::any_of(fill.added.begin(), fill.added.end(),
                                     [&](const Cell& first) { return inBlock(first, size, cell); });
    if (!covered) {
      fill.refused.push_back(cell);
    }
  }
  return fill;
}

// The chosen placement whose cells hold `cell` (its first cell), if any: a
// click there takes it out.
inline std::optional<Cell> chosenOver(const std::vector<Cell>& chosen, Cell size, Cell cell) {
  for (const Cell& first : chosen) {
    if (inBlock(first, size, cell)) {
      return first;
    }
  }
  return std::nullopt;
}

// Whether a placement of `size` cells from `first` may be added to the
// chosen ones (mitcad#3997: the pointer's cell shown before a click), and
// what keeps it out when not.
enum class Fit { Fits, Outside, Taken, Overlaps };

inline Fit fitAt(Cell first, Cell size, Cell cells, const std::vector<Cell>& chosen, const std::vector<Cell>& taken) {
  if (!onGrid(first, size, cells)) {
    return Fit::Outside;
  }
  const std::vector<Cell> mine = block(first, size);
  for (const Cell& cell : mine) {
    if (std::find(taken.begin(), taken.end(), cell) != taken.end()) {
      return Fit::Taken;
    }
  }
  for (const Cell& cell : mine) {
    if (chosenOver(chosen, size, cell)) {
      return Fit::Overlaps;
    }
  }
  return Fit::Fits;
}

// The placements for people, counted from 1: "(1, 1), (2, 1)"; past
// `most` of them, "… and 7 more" (untranslated; the caller's text frames it).
inline QString listText(const std::vector<Cell>& chosen, int most = 12) {
  QStringList parts;
  const int shown = std::min(static_cast<int>(chosen.size()), std::max(1, most));
  for (int i = 0; i < shown; ++i) {
    parts << QStringLiteral("(%1, %2)").arg(chosen[static_cast<std::size_t>(i)].x + 1)
                 .arg(chosen[static_cast<std::size_t>(i)].y + 1);
  }
  QString text = parts.join(QStringLiteral(", "));
  if (static_cast<int>(chosen.size()) > shown) {
    text += QStringLiteral(" %1 and %2 more").arg(QChar(0x2026)).arg(static_cast<int>(chosen.size()) - shown);
  }
  return text;
}

} // namespace mitcad::gridcells
