# SPDX-License-Identifier: MIT
# A gusset's wall-foot rounding and its chamfer's rounding over a side that
# narrows until their contacts meet: reported as overlapping and built one
# after the other, the chamfer's first (port patch 5016, mitcad#5016).
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_gusset_narrowing_side.cpp)
add_test(NAME geometry.fillet_gusset_narrowing_side COMMAND test_geometry_fillet_f_n fillet_gusset_narrowing_side)
