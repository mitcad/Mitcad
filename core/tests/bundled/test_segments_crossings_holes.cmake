# SPDX-License-Identifier: MIT
# Segment crossings of a plate with many holes whose edges' tolerances
# differ (mitcad#5048): analysis_segments_crossings finds each line's
# crossings as the line alone finds them, and the lines through the holes
# fast, also where holes touch at a corner; and through spline faces, each
# crossed by its own thread (mitcad#7336). One ctest per part.
target_sources(test_core_bridge PRIVATE tests/test_segments_crossings_holes.cpp)
foreach(part IN ITEMS plate touching splines)
  add_test(NAME core.segments_crossings_holes.${part} COMMAND test_core_bridge segments_crossings_holes ${part})
  set_tests_properties(core.segments_crossings_holes.${part} PROPERTIES TIMEOUT 300)
endforeach()
