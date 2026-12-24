# SPDX-License-Identifier: MIT
# A Contour's Tab Positions (mitcad#6197): clicks on edges kept as points
# of their own, taken out by a click on them, and read back. Plain Qt Core;
# MainWindowCam.cpp calls it too.
target_sources(test_app PRIVATE tests/cam_tab_positions.cpp cam/CamTabPositions.cpp cam/CamTabPositions.hpp)
