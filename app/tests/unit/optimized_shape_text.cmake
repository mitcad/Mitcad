# SPDX-License-Identifier: MIT
# A topology study's shape and iterations in words (mitcad#6973,
# simulate/OptimizedShapeText.hpp) and what the voxels change (mitcad#6634):
# plain Qt Core (SimulationUnits.cpp comes with simulation_units.cmake).
target_sources(test_app PRIVATE tests/optimized_shape_text.cpp simulate/OptimizedShapeText.cpp
               simulate/OptimizedShapeText.hpp)
