# SPDX-License-Identifier: MIT
# The edges and vertices of a section's clipped body named as the whole
# body's they are pieces of (mitcad#6991): a grooved disc whose circles are
# cut into two arcs each, and one of its two circles left alone.
target_sources(test_core_bridge PRIVATE tests/test_section_piece_names.cpp)
add_test(NAME core.section_piece_names COMMAND test_core_bridge section_piece_names)
set_tests_properties(core.section_piece_names PROPERTIES TIMEOUT 100)
