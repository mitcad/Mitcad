# SPDX-License-Identifier: MIT
# Draft from the silhouette of a freeform body (mitcad#7198): two bodies of
# elliptic sections whose side bulges by different amounts round the body,
# split at their silhouette along the pull and drafted from it (the volume,
# the angle all along the line, Check Geometry), one of them a flat oval
# whose rulings meet close above the line; and the precise measurement of a
# thin cell (mitcad#7003).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_freeform_silhouette.cpp)
add_test(NAME geometry.draft_freeform_silhouette COMMAND test_geometry_loft_shell draft_freeform_silhouette)
set_tests_properties(geometry.draft_freeform_silhouette PROPERTIES TIMEOUT 300)
