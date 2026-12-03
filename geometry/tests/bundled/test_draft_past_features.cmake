# SPDX-License-Identifier: MIT
# Drafts that run into features standing on or cut into the drafted faces'
# body, on designs of the stress corpus rebuilt from their dimensions: a
# boss over a cone's rim (the kernel's draft crashed), a boss the drafted
# side runs in under, a notch and a hole that break out through the drafted
# side (a spline's side with port patch 3080), and a notch a widening draft
# would close, refused in words (mitcad#3080).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_past_features.cpp)
add_test(NAME geometry.draft_past_features COMMAND test_geometry_loft_shell draft_past_features)
set_tests_properties(geometry.draft_past_features PROPERTIES TIMEOUT 300)
