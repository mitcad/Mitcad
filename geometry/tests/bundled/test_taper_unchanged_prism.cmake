# SPDX-License-Identifier: MIT
# A narrowing taper of a plate with a holed lug (mitcad#3000): from the
# height where the lug's walls nearly meet, the cut of the walls' bands gave
# back the untapered prism with a successful status; each case is now the
# tapered solid or a taper error, and the untapered extrusion the prism.
target_sources(test_geometry_booleans PRIVATE tests/test_taper_unchanged_prism.cpp)
add_test(NAME geometry.taper_unchanged_prism COMMAND test_geometry_booleans taper_unchanged_prism)
set_tests_properties(geometry.taper_unchanged_prism PROPERTIES TIMEOUT 300)
