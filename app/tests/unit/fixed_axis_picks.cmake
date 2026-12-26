# SPDX-License-Identifier: MIT
# A fixed plane and a fixed axis with an occurrence read as picks that give
# the same references back (mitcad#6685): a CAM setup's work axes in its
# panel. Plain Qt Core; framework/Selection.cpp is in test_app already.
target_sources(test_app PRIVATE tests/fixed_axis_picks.cpp)
