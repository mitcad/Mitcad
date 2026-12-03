# SPDX-License-Identifier: MIT
# Drafts of free-form faces and drafts that change the body's topology, on
# the two designs of the CAD acid tests that reported them, rebuilt from
# their dimensions: a cone's side drafted into holes cut near its rim, and
# an extruded spline's side drafted with the rounding of its top edge, with
# the port's patch 2971 (mitcad#2971).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_free_form.cpp)
add_test(NAME geometry.draft_free_form COMMAND test_geometry_loft_shell draft_free_form)
set_tests_properties(geometry.draft_free_form PROPERTIES TIMEOUT 300)
