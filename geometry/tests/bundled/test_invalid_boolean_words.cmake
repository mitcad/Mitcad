# SPDX-License-Identifier: MIT
# A boolean's invalid result refused in words that say why (mitcad#3157):
# a face's outline open at a seam the tool body meets, crossing outlines,
# edges widened far beyond the modelling tolerance, the error's message and
# detail; a finding kept only in a holder's context, a body with an edge
# left far off its faces, a tool running along a face's seam, and the stress
# corpus's hole leaving a 1e-7 mm wall on a rounded cylinder's seam
# (built since port patch 3382, mitcad#3382, removing what the hole turned
# off the seam removes); a fillet's refusal in words from the checker's
# finding alone (mitcad#4417).
target_sources(test_geometry_booleans PRIVATE tests/test_invalid_boolean_words.cpp)
add_test(NAME geometry.invalid_boolean_words COMMAND test_geometry_booleans invalid_boolean_words)
