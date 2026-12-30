# SPDX-License-Identifier: MIT
# The Object snap menu's gesture on the sheet view (mitcad#7755): Shift +
# right-click at a drafting point prompt taken once, the menu event with the
# press or after the release. Plain Qt Widgets on the offscreen platform; the
# sheet view's other sources come with drawing_sheet_view.cmake.
target_sources(test_app PRIVATE tests/draft_snap_menu.cpp drawings/DraftSnapMenu.cpp drawings/DraftSnapMenu.hpp
                                drawings/DrawingSheetView.cpp drawings/DrawingSheetView.hpp)
