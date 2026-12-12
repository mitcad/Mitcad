# SPDX-License-Identifier: MIT
# Hole Selection on Drill (H1b): the Drill panel's line about the holes a
# drilling drills. Plain Qt Core; MainWindowCam.cpp in test_app calls it too.
target_sources(test_app PRIVATE tests/cam_holes.cpp cam/CamHoles.cpp cam/CamHoles.hpp)
