# SPDX-License-Identifier: MIT
# A design's modeless windows hidden and shown with its tab (mitcad#6691):
# the marked windows of a page hidden, back at their places, not those
# closed meanwhile; Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/design_windows.cpp framework/DesignWindows.cpp framework/DesignWindows.hpp)
