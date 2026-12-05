# SPDX-License-Identifier: MIT
# Where a click hit a picked entity kept with it (mitcad#3410, GitHub
# mitcad/Mitcad#1152): a right click fills the point of the same entity
# selected before without one and keeps one it has, never from another
# entity (a body selected whole, another occurrence); a leader input's
# repick moves its entry's point. framework/Selection.cpp is in test_app
# already.
target_sources(test_app PRIVATE tests/hit_points.cpp view/HitPoints.cpp view/HitPoints.hpp)
