# SPDX-License-Identifier: MIT
# The drawing sheet's wheel follows Reverse the zoom direction
# (mitcad#5407). The sheet's sources come with drawing_sheet_view.cmake.
target_sources(test_app PRIVATE tests/sheet_wheel_zoom.cpp)
