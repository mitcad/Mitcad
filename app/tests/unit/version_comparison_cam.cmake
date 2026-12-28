# SPDX-License-Identifier: MIT
# The design's CAM in the Version History window's comparison
# (mitcad#7223): its words in the interface language and the lines that
# select a row of the Browser (files/VersionComparison.cpp is in test_app
# already, tests/unit/version_comparison.cmake).
target_sources(test_app PRIVATE tests/version_comparison_cam.cpp)
