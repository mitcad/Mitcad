# SPDX-License-Identifier: MIT
# A rounding that rolls on past its chain's end inside the body's material
# (mitcad#4231): a block whose bottom is continued at the chain's end by a
# face rising at 10 or 20 degrees, the side's bottom edge rounded 1; built,
# not refused as a face run on past the end, reaching r / tan(angle) past it
# within the block, the material taken away exact (the case of a corpus
# design whose plate rim roundings fell back on such a refusal).
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_run_on_into_material.cpp)
add_test(NAME geometry.fillet_run_on_into_material COMMAND test_geometry_fillet_o_s fillet_run_on_into_material)
set_tests_properties(geometry.fillet_run_on_into_material PROPERTIES TIMEOUT 300)
