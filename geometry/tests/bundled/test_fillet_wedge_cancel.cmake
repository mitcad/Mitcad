# SPDX-License-Identifier: MIT
# A cancel stops the reported wedge's second fillet wherever it is
# (mitcad#3813, a follow-up of mitcad#3708): its bottom face rounded after
# its top face, at half its thickness, wider and a little narrower; no
# stretch without a cancel check longer than a few seconds, and a cancel at
# questions spread over the run returns within them.
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_wedge_cancel.cpp)
add_test(NAME geometry.fillet_wedge_cancel COMMAND test_geometry_fillet_t_z fillet_wedge_cancel)
set_tests_properties(geometry.fillet_wedge_cancel PROPERTIES TIMEOUT 600)
