# SPDX-License-Identifier: MIT
# A sketch point one turn about a curved face's axis either way (mitcad#3324):
# Qt Core and OCCT's geometry.
target_sources(test_app PRIVATE tests/sketch_surface_turns.cpp sketch/SketchSurface.cpp sketch/SketchSurface.hpp)
target_link_libraries(test_app PRIVATE TKMesh TKTopAlgo TKBRep)
