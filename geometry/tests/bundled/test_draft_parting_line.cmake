# SPDX-License-Identifier: MIT
# Draft from a parting line (mitcad#4618): a round body's side split along
# a wavy line in no plane, its upper piece drafted from that line (the
# material removed, the angle at the line, Other Side),
# a box's straight case against the draft about fixed edges, and one face
# given where both faces beside a curved edge fall away from it
# (mitcad#5808), and a barrel drafted from its widest circle, whose drafted
# face, an exact cone, crosses the old side (mitcad#7003).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_parting_line.cpp)
add_test(NAME geometry.draft_parting_line COMMAND test_geometry_loft_shell draft_parting_line)
set_tests_properties(geometry.draft_parting_line PROPERTIES TIMEOUT 300)
