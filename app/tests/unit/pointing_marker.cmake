# SPDX-License-Identifier: MIT
# When a direction marker's arrow is seen end-on, and when a command's drag
# arrow stands for it (mitcad#6564). Qt Gui and OCCT points.
target_sources(test_app PRIVATE tests/pointing_marker.cpp framework/PointingMarker.cpp framework/PointingMarker.hpp)
