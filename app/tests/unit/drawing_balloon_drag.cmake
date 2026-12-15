# SPDX-License-Identifier: MIT
# A balloon dragged on a drawing's sheet (mitcad#4620): its live preview
# in place of the saved balloon at any zoom, Esc puts it back, a release
# commits one move. Plain Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/drawing_balloon_drag.cpp drawings/DrawingSheetView.cpp
                                drawings/DrawingSheetView.hpp)
