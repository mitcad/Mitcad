# SPDX-License-Identifier: MIT
# Several cells at once on a grid in Place Component (mitcad#3997): the
# cell logic of commands/GridCells.hpp, plain C++ and Qt Core.
target_sources(test_app PRIVATE tests/grid_cells.cpp commands/GridCells.hpp)
