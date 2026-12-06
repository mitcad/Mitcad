# SPDX-License-Identifier: MIT
# Drafts of extruded spline sides whose rims are rounded, notched or stood
# on, rebuilt from stress-corpus designs: the drafted rim on the side's own
# section, a vertex between rim pieces kept on the rim, the drafted side
# periodic so a rounding runs over its seam, a notch taken away before the
# rounding is made again (mitcad#3459).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_free_form_rims.cpp)
add_test(NAME geometry.draft_free_form_rims COMMAND test_geometry_loft_shell draft_free_form_rims)
set_tests_properties(geometry.draft_free_form_rims PROPERTIES TIMEOUT 300)
