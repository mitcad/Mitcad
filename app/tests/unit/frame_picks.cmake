# SPDX-License-Identifier: MIT
# Straight curve features as lines, points and sketch circles for frames
# (mitcad#5478): what the Line inputs, Coordinate System's Origin and axes
# and Move/Copy's frame axes take, and a curve pick written as
# `{"feature"}` and loaded back; plain Qt Core (Selection.cpp is the
# test's own).
target_sources(test_app PRIVATE tests/frame_picks.cpp commands/FramePicks.cpp commands/FramePicks.hpp)
