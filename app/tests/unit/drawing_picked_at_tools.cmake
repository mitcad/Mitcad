# SPDX-License-Identifier: MIT
# Where a symbol's pick was clicked, sent with its command (mitcad#4109):
# plain Qt Core; the tools' sources come with drawing_tools.cmake.
target_sources(test_app PRIVATE tests/drawing_picked_at_tools.cpp)
