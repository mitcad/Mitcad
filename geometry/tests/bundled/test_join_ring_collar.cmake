# SPDX-License-Identifier: MIT
# A ring joined with a collar keeps its seams, and booleans and the
# interference check find a pin wider than its eye (mitcad#6097), also where
# healing gave the ring its seams at the eye (mitcad#6103). A rounded rim cut
# open and put back has one seam round its tube again, and the piece goes
# back although it shares its surfaces with the rest (mitcad#5992).

target_sources(test_geometry_booleans PRIVATE tests/test_join_ring_collar.cpp)
target_link_libraries(test_geometry_booleans PRIVATE mitcad_geometry_analysis TKShHealing)
add_test(NAME geometry.join_ring_collar COMMAND test_geometry_booleans join_ring_collar)
