# SPDX-License-Identifier: MIT
# A mill setup's toolpath patterns in the app (PT2): what the Browser says of
# a pattern, the setup's patterns as cam_setup_edit takes them, and the
# Pattern panel's Skipped Copies, quantities and copies' places. Plain Qt
# Core, with cam_toolpaths.cmake's cam/CamToolpaths.cpp; BrowserPanel.cpp and
# BrowserController.cpp in test_app call it too.
target_sources(test_app PRIVATE tests/cam_patterns.cpp cam/CamPatterns.cpp cam/CamPatterns.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
