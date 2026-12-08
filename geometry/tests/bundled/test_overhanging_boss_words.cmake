# SPDX-License-Identifier: MIT
# The stress corpus's plate with a boss overhanging its rim by 0.000001 mm,
# chamfered and drafted: built, or refused saying where the geometry kernel
# stopped (port patch 3385) or why taking the boss away does not help;
# never the bare guesses (mitcad#3385); its top's loop chamfered or
# rounded refused as a convex and a concave dressup meeting in a sharp
# corner of the top (round 3).
target_sources(test_geometry_chamfer PRIVATE tests/test_overhanging_boss_words.cpp)
add_test(NAME geometry.overhanging_boss_words COMMAND test_geometry_chamfer overhanging_boss_words)
set_tests_properties(geometry.overhanging_boss_words PROPERTIES TIMEOUT 300)
