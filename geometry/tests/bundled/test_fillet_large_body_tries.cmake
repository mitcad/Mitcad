# SPDX-License-Identifier: MIT
# Work a rounding on a large body left out where it does not change the
# result: the groups of one kind tried alone first only where that pays on
# the body (detail::alone_first_pays), and the corner past a concave end
# told as material without a boolean (detail::corner_past_end_filled); a
# pocket's upright corners rounded as the kernel rounds them (mitcad#5617).
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_large_body_tries.cpp)
add_test(NAME geometry.fillet_large_body_tries COMMAND test_geometry_fillet_f_n fillet_large_body_tries)
set_tests_properties(geometry.fillet_large_body_tries PROPERTIES TIMEOUT 120)
