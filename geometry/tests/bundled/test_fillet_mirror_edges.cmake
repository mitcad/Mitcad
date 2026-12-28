# SPDX-License-Identifier: MIT
# A fillet on two edges of a symmetric body that mirror each other
# (mitcad#6944, MitCad Cloud report #2496 reduced): each edge runs along a
# wall whose top an earlier rounding takes away down to nothing. The rounding
# on each side, both picked together and each alone, ends where its wall does
# and mirrors the other side's.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_mirror_edges.cpp)
add_test(NAME geometry.fillet_mirror_edges COMMAND test_geometry_fillet_f_n fillet_mirror_edges)
# (Traced with the kernel's contours, which changes no result: the log shows
# where two sides that differ part, line by line, also when a build throws.)
set_tests_properties(geometry.fillet_mirror_edges PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=contours")
