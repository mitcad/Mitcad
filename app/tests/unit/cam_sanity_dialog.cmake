# SPDX-License-Identifier: MIT
# Sanity Check's report window (mitcad#8011): its page's words and pictures,
# and that it fits a narrow window with large text, on the offscreen platform
# (Qt Widgets, Qt Svg).
target_sources(test_app PRIVATE tests/cam_sanity_dialog.cpp cam/CamSanityDialog.cpp cam/CamSanityDialog.hpp)
