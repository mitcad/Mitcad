// SPDX-License-Identifier: MIT
// The places of the orientation cube's log asked at few of them
// (view/PickGrid.hpp, mitcad#6429): the same grid as asking every cell for
// a cube's hexagon with narrow edge zones between its faces, a flat box of
// a few cells, a thin arm that lies between the nodes and an empty corner,
// each cell asked at most once and the cube's corner at under half of its
// cells; grids of one row, one column, one cell and none.
#include "UnitTests.hpp"
#include "view/PickGrid.hpp"

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <functional>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pick_grid.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

struct Asked {
  bool same = false;        // the grid of asking every cell
  bool once = true;         // no cell asked twice
  std::size_t probes = 0;
};

Asked ask(int columns, int rows, int pitch, const std::function<int(int, int)>& field) {
  std::vector<int> every;
  for (int j = 0; j < rows; ++j) {
    for (int i = 0; i < columns; ++i) {
      every.push_back(field(i, j));
    }
  }
  Asked result;
  std::vector<int> times(every.size(), 0);
  const std::vector<int> grid = mitcad::pickGrid(columns, rows, pitch, [&](int i, int j) {
    ++result.probes;
    const std::size_t at = static_cast<std::size_t>(j * columns + i);
    result.once = result.once && ++times[at] == 1;
    return field(i, j);
  });
  result.same = grid == every;
  return result;
}

// An isometric cube around (50, 50) as its corner shows it: a hexagon of
// three faces (0 top, 1 left, 2 right) with zones a cell or two wide where they
// meet (3 to 5) and one along the outline (6); -1 beside it.
int cube(int i, int j) {
  const double x = i - 50.0;
  const double y = j - 50.0;
  const double reach = std::fmax(std::fabs(x) / 0.866, std::fabs(x) * 0.577 + std::fabs(y));
  if (reach > 28.0) return -1;
  if (reach > 26.0) return 6;
  const double slope = y + std::fabs(x) * 0.577;
  if (std::fabs(x) < 1.0 && y > 0.0) return 3;
  if (std::fabs(slope) < 1.0) return x < 0.0 ? 4 : 5;
  if (slope < 0.0) return 0;
  return x < 0.0 ? 1 : 2;
}

} // namespace

int pickGridTests() {
  failures = 0;
  const Asked corner = ask(100, 100, 4, cube);
  CHECK(corner.same);
  CHECK(corner.once);
  CHECK(corner.probes < 5000); // of 10000

  // A flat box a few cells high, off the nodes.
  const Asked flat = ask(75, 75, 4, [](int i, int j) {
    if (i < 21 || i > 54 || j < 33 || j > 38) return -1;
    return j < 35 ? 1 : 2;
  });
  CHECK(flat.same);
  CHECK(flat.once);

  // An arm one cell wide between the nodes' rows, reaching out of a block
  // of cells: followed to its end.
  const Asked arm = ask(60, 60, 4, [](int i, int j) {
    if (i >= 8 && i <= 20 && j >= 8 && j <= 20) return 1;
    return j == 14 && i > 20 && i < 51 ? 2 : -1;
  });
  CHECK(arm.same);
  CHECK(arm.once);

  // Nothing there: the nodes alone.
  const auto empty = [](int, int) { return -1; };
  const Asked none = ask(101, 101, 4, empty);
  CHECK(none.same);
  CHECK(none.probes == std::size_t{26} * 26);

  // The smallest grids, and sizes that the pitch does not divide.
  const auto stripes = [](int i, int j) { return (i + j) / 3; };
  for (const int columns : {1, 2, 5, 11}) {
    for (const int rows : {1, 2, 6, 9}) {
      const Asked small = ask(columns, rows, 4, stripes);
      CHECK(small.same);
      CHECK(small.once);
    }
  }
  CHECK(mitcad::pickGrid(0, 5, 4, empty).empty());
  CHECK(mitcad::pickGrid(5, 0, 4, empty).empty());
  return failures;
}
MITCAD_UNIT_TEST(pickGridTests);
