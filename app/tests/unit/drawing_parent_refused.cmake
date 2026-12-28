# SPDX-License-Identifier: MIT
# Section, Projected and Auxiliary View turned down at the first click on a
# view of the drafting (mitcad#6960) on the sheet view. Plain Qt Widgets on
# the offscreen platform; the tools' sources come with drawing_tools.cmake.
target_sources(test_app PRIVATE tests/drawing_parent_refused.cpp drawings/DrawingSheetView.cpp
                                drawings/DrawingSheetView.hpp drawings/ViewName.hpp)
