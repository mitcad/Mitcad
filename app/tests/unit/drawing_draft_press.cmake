# SPDX-License-Identifier: MIT
# A drafting command's click on the sheet view whose release comes during the
# press or never (mitcad#7274). Plain Qt Widgets on the offscreen platform;
# the sheet view's other sources come with drawing_sheet_view.cmake.
target_sources(test_app PRIVATE tests/drawing_draft_press.cpp drawings/DrawingSheetView.cpp
                                drawings/DrawingSheetView.hpp)
