# SPDX-License-Identifier: MIT
# The stress corpus's plate with a boss overhanging its rim by 0.000001 mm,
# its top's loop chamfered: built, or refused saying where the geometry kernel
# stopped (port patch 3385, mitcad#3385), never the bare guess: a convex and a
# concave bevel meeting in a sharp corner of the top (round 3).
target_sources(test_geometry_chamfer PRIVATE tests/test_overhanging_boss_words.cpp)
add_test(NAME geometry.overhanging_boss_words COMMAND test_geometry_chamfer overhanging_boss_words)
set_tests_properties(geometry.overhanging_boss_words PROPERTIES TIMEOUT 300)
