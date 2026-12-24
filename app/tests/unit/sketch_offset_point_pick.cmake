# SPDX-License-Identifier: MIT
# Which point a constraint takes where a point of the sketch lies on a
# derived offset's computed point (mitcad#6428, GitHub mitcad/Mitcad#1896):
# the sketch model's data.
target_sources(test_app PRIVATE tests/sketch_offset_point_pick.cpp sketch/OffsetPointPick.cpp
                                sketch/OffsetPointPick.hpp)
