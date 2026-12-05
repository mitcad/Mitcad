# SPDX-License-Identifier: MIT
# Smooth wheel zoom (mitcad#3367): a burst of wheel steps glides to the zoom
# the steps give one by one, coalesces, turns at a reversal and ends; plain
# C++.
target_sources(test_app PRIVATE tests/wheel_zoom_glide.cpp view/WheelZoomGlide.hpp)
