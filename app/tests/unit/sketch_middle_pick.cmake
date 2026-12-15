# SPDX-License-Identifier: MIT
# The pick at a line's or arc's middle in the constraint tools
# (mitcad#3403, mitcad#4629, GitHub mitcad/Mitcad#1605): Coincident takes
# the midpoint in either order, a curve that completes Horizontal/Vertical
# or Symmetry is the curve; plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_middle_pick.cpp sketch/MiddlePick.cpp sketch/MiddlePick.hpp)
