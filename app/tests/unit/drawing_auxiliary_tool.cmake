# SPDX-License-Identifier: MIT
# Auxiliary View (mitcad#5184): the tool's place, words and clicks (a
# straight edge, then the place) and its viewing arrow's drag. Plain Qt
# Widgets on the offscreen platform; the tools' sources come with
# drawing_tools.cmake.
target_sources(test_app PRIVATE tests/drawing_auxiliary_tool.cpp drawings/DrawingSheetView.cpp
                                drawings/DrawingSheetView.hpp)
