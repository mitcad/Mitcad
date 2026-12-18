# SPDX-License-Identifier: MIT
# A fin whose end is a chord of a circle joined within the import's
# tolerance beside a fin whose end lies on the circle: the 6.3 µm groove
# between them stays, as in the file (mitcad#4868).
target_sources(test_geometry_booleans PRIVATE tests/test_chord_groove_join.cpp)
add_test(NAME geometry.chord_groove_join COMMAND test_geometry_booleans chord_groove_join)
