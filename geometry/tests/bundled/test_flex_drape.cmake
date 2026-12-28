# SPDX-License-Identifier: MIT
# Flex drape (mitcad#1713): a hose draped over a cylinder from its pinned
# ends, a stiff hose hanging wider than a limp wire, a swing that comes to
# rest, the nodes beside a pinned end and past a narrow bore, and the work of
# a step.
target_sources(test_geometry_sheet PRIVATE tests/test_flex_drape.cpp)
add_test(NAME geometry.flex_drape COMMAND test_geometry_sheet flex_drape)
set_tests_properties(geometry.flex_drape PROPERTIES TIMEOUT 300)
