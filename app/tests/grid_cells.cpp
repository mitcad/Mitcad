// SPDX-License-Identifier: MIT
// Several cells at once on a grid in Place Component (mitcad#3997,
// commands/GridCells.hpp): a click toggles a placement (a chosen one taken
// out by a click on any of its cells), a drag chooses the free cells of
// the block of cells between its press and its end, the pointer's cell
// tells whether a placement fits there, Fill Free Cells chooses every free
// cell in rows and skips the taken cells and overlaps (also for a 2 x 1 bin
// turned a quarter), and the chosen placements that overlap, cover a taken
// cell or leave the grid are told. The click's cell is the model's (the footprint centred where
// the click meets the grid), counted from 0; the card counts from 1.
#include "UnitTests.hpp"
#include "commands/GridCells.hpp"

#include <cstdio>
#include <vector>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "grid_cells.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::gridcells::Cell;
using mitcad::gridcells::Point;
namespace gc = mitcad::gridcells;

using Cells = std::vector<Cell>;

} // namespace

int gridCellsTests() {
  const Point pitch{42.0, 42.0};
  const Cell grid{4, 3};
  const Cell one{1, 1};

  // The cell under a click and the first cell of a footprint centred there,
  // kept on the grid, as the model counts them.
  CHECK((gc::cellUnder({50.0, 10.0}, pitch, grid) == Cell{1, 0}));
  CHECK((gc::cellUnder({-5.0, 500.0}, pitch, grid) == Cell{0, 2}));
  CHECK((gc::firstCellAt({63.0, 21.0}, pitch, one, grid) == Cell{1, 0}));
  // A 2 x 1 footprint centred at the line between cells 1 and 2.
  CHECK((gc::firstCellAt({84.0, 21.0}, pitch, Cell{2, 1}, grid) == Cell{1, 0}));
  // At the grid's end: kept on it.
  CHECK((gc::firstCellAt({165.0, 21.0}, pitch, Cell{2, 1}, grid) == Cell{2, 0}));
  // The middle a placement is aimed at gives its first cell back.
  for (const Cell& size : {one, Cell{2, 1}, Cell{1, 2}}) {
    const Cell first{1, 1};
    CHECK((gc::firstCellAt(gc::blockMiddle(first, size, pitch), pitch, size, grid) == first));
  }

  // Clicks toggle: a free cell added, a chosen one taken out.
  Cells chosen;
  CHECK(gc::toggle(chosen, one, {0, 0}, {0, 0}));
  CHECK(gc::toggle(chosen, one, {1, 0}, {1, 0}));
  CHECK((chosen == Cells{{0, 0}, {1, 0}}));
  CHECK(!gc::toggle(chosen, one, {0, 0}, {0, 0}));
  CHECK((chosen == Cells{{1, 0}}));
  CHECK(gc::toggle(chosen, one, {0, 0}, {0, 0}));
  CHECK((chosen == Cells{{1, 0}, {0, 0}}));
  // A 2 x 1 placement taken out by a click on its second cell.
  Cells wide{{0, 0}};
  CHECK(!gc::toggle(wide, Cell{2, 1}, {1, 0}, {0, 0}));
  CHECK(wide.empty());

  // A drag over the grid (mitcad#3997): the press must be on the grid, the
  // pointer's end is kept on it, and the block is every cell between the
  // two, whichever corner either is.
  CHECK((gc::cellOn({50.0, 10.0}, pitch, grid) == Cell{1, 0}));
  CHECK((gc::cellOn({168.0, 126.0}, pitch, grid) == Cell{3, 2}));
  CHECK(!gc::cellOn({-0.5, 10.0}, pitch, grid));
  CHECK(!gc::cellOn({50.0, 126.5}, pitch, grid));
  CHECK((gc::between({0, 1}, {1, 2}) == gc::Block{{0, 1}, {2, 2}}));
  CHECK((gc::between({3, 2}, {1, 0}) == gc::Block{{1, 0}, {3, 3}}));
  CHECK((gc::between({2, 1}, {2, 1}) == gc::Block{{2, 1}, {1, 1}}));
  CHECK((gc::between({0, 1}, gc::cellUnder({500.0, -20.0}, pitch, grid)) == gc::Block{{0, 0}, {4, 2}}));
  // The free cells of the block chosen in rows, the chosen and taken ones
  // skipped and told as cells where the footprint cannot go.
  const gc::Block area{{0, 1}, {2, 2}};
  const gc::BlockFill inArea = gc::fillBlock({{1, 0}, {1, 1}}, one, grid, {{1, 2}}, area);
  CHECK((inArea.added == Cells{{0, 1}, {0, 2}}));
  CHECK((inArea.refused == Cells{{1, 1}, {1, 2}}));
  // A 2 x 1 footprint needs two free cells of the block side by side.
  const gc::BlockFill wideArea = gc::fillBlock({}, Cell{2, 1}, grid, {{1, 2}}, {{0, 1}, {3, 2}});
  CHECK((wideArea.added == Cells{{0, 1}}));
  CHECK((wideArea.refused == Cells{{2, 1}, {0, 2}, {1, 2}, {2, 2}}));
  // Released, the same cells are added to the chosen ones by pack.
  Cells dragged{{1, 0}};
  CHECK((gc::pack(dragged, one, grid, {}, [area](Cell cell) { return gc::inBlock(area.first, area.size, cell); }) ==
         Cells{{0, 1}, {1, 1}, {0, 2}, {1, 2}}));
  CHECK((dragged == Cells{{1, 0}, {0, 1}, {1, 1}, {0, 2}, {1, 2}}));

  // The pointer's cell with cells chosen (mitcad#3997): a free cell fits, a
  // taken one or one of a chosen placement does not, nor a footprint past
  // the grid's end; the chosen placement under the pointer is found.
  const Cells picked{{1, 0}};
  CHECK(gc::fitAt({2, 0}, one, grid, picked, {{0, 2}}) == gc::Fit::Fits);
  CHECK(gc::fitAt({0, 2}, one, grid, picked, {{0, 2}}) == gc::Fit::Taken);
  CHECK(gc::fitAt({0, 0}, Cell{2, 1}, grid, picked, {}) == gc::Fit::Overlaps);
  CHECK(gc::fitAt({3, 0}, Cell{2, 1}, grid, {}, {}) == gc::Fit::Outside);
  CHECK((gc::chosenOver(Cells{{0, 0}}, Cell{2, 1}, {1, 0}) == Cell{0, 0}));
  CHECK(!gc::chosenOver(Cells{{0, 0}}, Cell{2, 1}, {2, 0}));

  // Fill Free Cells: every free cell, in rows from the first, the taken
  // ones and the chosen ones skipped.
  Cells filled{{3, 2}};
  CHECK((gc::pack(filled, one, grid, {{0, 0}, {2, 1}}, {}) ==
         Cells{{1, 0}, {2, 0}, {3, 0}, {0, 1}, {1, 1}, {3, 1}, {0, 2}, {1, 2}, {2, 2}}));
  CHECK(filled.size() == 10);
  // A 2 x 1 bin turned a quarter covers 1 x 2 cells: on 3 x 2 cells with
  // the cell (1, 0) taken, the first and third columns.
  Cells turned;
  CHECK((gc::pack(turned, Cell{1, 2}, Cell{3, 2}, {{1, 0}}, {}) == Cells{{0, 0}, {2, 0}}));
  // Not turned, 2 x 1 on 4 x 3 with (1, 1) taken: no overlaps, in rows.
  Cells rows;
  CHECK((gc::pack(rows, Cell{2, 1}, grid, {{1, 1}}, {}) == Cells{{0, 0}, {2, 0}, {2, 1}, {0, 2}, {2, 2}}));
  // A footprint larger than the grid: nothing.
  Cells none;
  CHECK(gc::pack(none, Cell{5, 1}, grid, {}, {}).empty());

  // The problems told before Place.
  CHECK(gc::problemsOf({{0, 0}, {1, 0}}, one, grid, {}).empty());
  const gc::Problems overlap = gc::problemsOf({{0, 0}, {1, 0}, {3, 0}}, Cell{2, 1}, grid, {});
  CHECK((overlap.overlapping == Cells{{0, 0}, {1, 0}}));
  CHECK(overlap.onTaken.empty());
  // (3, 0) with 2 x 1 cells runs off the grid of 4.
  CHECK((overlap.outside == Cells{{3, 0}}));
  const gc::Problems onTaken = gc::problemsOf({{0, 0}, {2, 2}}, Cell{1, 2}, grid, {{0, 1}});
  CHECK((onTaken.onTaken == Cells{{0, 0}}));
  CHECK((onTaken.outside == Cells{{2, 2}}));
  CHECK(onTaken.overlapping.empty());

  // The card's list, from 1, shortened past its most.
  CHECK(gc::listText({{0, 0}, {2, 1}}) == QStringLiteral("(1, 1), (3, 2)"));
  CHECK(gc::listText({{0, 0}, {1, 0}, {2, 0}}, 2) ==
        QStringLiteral("(1, 1), (2, 1) %1 and 1 more").arg(QChar(0x2026)));
  return failures;
}
MITCAD_UNIT_TEST(gridCellsTests);
