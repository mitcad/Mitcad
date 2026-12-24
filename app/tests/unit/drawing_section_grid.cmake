# SPDX-License-Identifier: MIT
# Snap to Grid for Section View's clicks and a placed section's dragged
# corners and legs (mitcad#6124) on the sheet view. Plain Qt Widgets on the
# offscreen platform; the tools' sources come with drawing_tools.cmake.
target_sources(test_app PRIVATE tests/drawing_section_grid.cpp drawings/DrawingSheetView.cpp
                                drawings/DrawingSheetView.hpp)
