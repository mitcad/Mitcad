// SPDX-License-Identifier: MIT
#pragma once

// What picks at each place of a grid, asked at few of the places
// (mitcad#6429). The orientation cube's logged places
// (OcctViewer::logOrientationCube) need the part of the cube under every
// second pixel of its corner, and a pick costs far more than the rest: most
// of the places lie beside the cube or well inside one of its faces, where
// the places around them already tell the answer.

#include <algorithm>
#include <cstddef>
#include <functional>
#include <utility>
#include <vector>

namespace mitcad {

// The values of `probe` (column, row) at every cell of the grid, row by
// row. Every `pitch`-th column and row and the last ones are nodes, and the
// blocks between them are asked at their corners first. A block whose
// corners differ is asked at every cell, and so is the block beside it
// where their shared side is not of one value: a border between two values
// is followed from block to block. A block left out takes its corners'
// value. The result is the one of asking every cell, except for an island
// that no node and no followed border meets (narrower than `pitch` cells
// and touching nothing else): the cube's parts always touch.
inline std::vector<int> pickGrid(int columns, int rows, int pitch, const std::function<int(int, int)>& probe) {
  if (columns <= 0 || rows <= 0) {
    return {};
  }
  const auto index = [columns](int i, int j) {
    return static_cast<std::size_t>(j) * static_cast<std::size_t>(columns) + static_cast<std::size_t>(i);
  };
  const std::size_t cells = static_cast<std::size_t>(columns) * static_cast<std::size_t>(rows);
  std::vector<int> grid(cells, 0);
  std::vector<char> known(cells, 0);
  const auto value = [&](int i, int j) {
    const std::size_t at = index(i, j);
    if (known[at] == 0) {
      grid[at] = probe(i, j);
      known[at] = 1;
    }
    return grid[at];
  };
  // The nodes along one direction: at least two, so that there is a block.
  const auto nodes = [step = std::max(pitch, 1)](int count) {
    std::vector<int> at;
    for (int i = 0; i < count - 1; i += step) {
      at.push_back(i);
    }
    at.push_back(count - 1);
    if (at.size() == 1) {
      at.push_back(count - 1);
    }
    return at;
  };
  const std::vector<int> x = nodes(columns);
  const std::vector<int> y = nodes(rows);
  const int across = static_cast<int>(x.size()) - 1;
  const int down = static_cast<int>(y.size()) - 1;
  const auto block = [across](int bi, int bj) {
    return static_cast<std::size_t>(bj) * static_cast<std::size_t>(across) + static_cast<std::size_t>(bi);
  };
  const auto left = [&x](int bi) { return x[static_cast<std::size_t>(bi)]; };
  const auto right = [&x](int bi) { return x[static_cast<std::size_t>(bi) + 1]; };
  const auto top = [&y](int bj) { return y[static_cast<std::size_t>(bj)]; };
  const auto bottom = [&y](int bj) { return y[static_cast<std::size_t>(bj) + 1]; };

  std::vector<char> whole(static_cast<std::size_t>(across) * static_cast<std::size_t>(down), 0);
  std::vector<std::pair<int, int>> pending;
  const auto askWhole = [&](int bi, int bj) {
    if (bi < 0 || bj < 0 || bi >= across || bj >= down || whole[block(bi, bj)] != 0) {
      return;
    }
    whole[block(bi, bj)] = 1;
    pending.emplace_back(bi, bj);
  };
  for (int bj = 0; bj < down; ++bj) {
    for (int bi = 0; bi < across; ++bi) {
      const int corner = value(left(bi), top(bj));
      const bool upperRight = value(right(bi), top(bj)) == corner;
      const bool lowerLeft = value(left(bi), bottom(bj)) == corner;
      const bool lowerRight = value(right(bi), bottom(bj)) == corner;
      if (!upperRight || !lowerLeft || !lowerRight) {
        askWhole(bi, bj);
      }
    }
  }
  while (!pending.empty()) {
    const auto [bi, bj] = pending.back();
    pending.pop_back();
    const int x0 = left(bi);
    const int x1 = right(bi);
    const int y0 = top(bj);
    const int y1 = bottom(bj);
    bool upperSide = true;
    bool lowerSide = true;
    bool leftSide = true;
    bool rightSide = true;
    for (int j = y0; j <= y1; ++j) {
      for (int i = x0; i <= x1; ++i) {
        const int here = value(i, j);
        upperSide = upperSide && (j != y0 || here == value(x0, y0));
        lowerSide = lowerSide && (j != y1 || here == value(x0, y1));
        leftSide = leftSide && (i != x0 || here == value(x0, y0));
        rightSide = rightSide && (i != x1 || here == value(x1, y0));
      }
    }
    if (!upperSide) askWhole(bi, bj - 1);
    if (!lowerSide) askWhole(bi, bj + 1);
    if (!leftSide) askWhole(bi - 1, bj);
    if (!rightSide) askWhole(bi + 1, bj);
  }
  for (int bj = 0; bj < down; ++bj) {
    for (int bi = 0; bi < across; ++bi) {
      if (whole[block(bi, bj)] != 0) {
        continue;
      }
      const int all = grid[index(left(bi), top(bj))];
      for (int j = top(bj); j <= bottom(bj); ++j) {
        for (int i = left(bi); i <= right(bi); ++i) {
          const std::size_t at = index(i, j);
          if (known[at] == 0) {
            grid[at] = all;
          }
        }
      }
    }
  }
  return grid;
}

} // namespace mitcad
