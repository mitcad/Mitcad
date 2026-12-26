# SPDX-License-Identifier: MIT
# The drawing tools' directions tested at the pointer on a coarse grid
# (mitcad#5638): plain plane geometry and the sketch snapper.
target_sources(test_app PRIVATE tests/pointer_direction.cpp sketch/PointerDirection.cpp sketch/PointerDirection.hpp
                                sketch/SketchSnap.cpp sketch/BodyGeometry.cpp sketch/SketchGeometry.cpp
                                sketch/PolygonSegments.cpp sketch/SymbolFilter.cpp)
