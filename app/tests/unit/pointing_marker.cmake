# SPDX-License-Identifier: MIT
# A direction marker's arrow as it is painted on light and dark view
# backgrounds, and when a command's drag arrow stands for it (mitcad#6564).
# Qt Gui and OCCT points.
target_sources(test_app PRIVATE tests/pointing_marker.cpp framework/PointingMarker.cpp framework/PointingMarker.hpp)
