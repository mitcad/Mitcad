# SPDX-License-Identifier: MIT
# A drawing's texts painted as wide as the model lays them out
# (mitcad#4412): the sheet's face and its paint on the offscreen platform.
# The sheet's sources come with drawing_sheet_view.cmake.
target_sources(test_app PRIVATE tests/drawing_text_width.cpp)
