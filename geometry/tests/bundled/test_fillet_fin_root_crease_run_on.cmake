# SPDX-License-Identifier: MIT
# A fin's root on a concave hub rounded over a slight crease of its wall,
# the rounding running on along the tip's root (port patch 2768), without
# the concave check's warning of a rounding hanging out past the wall
# (mitcad#2943, GitHub #845).
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_fin_root_crease_run_on.cpp)
add_test(NAME geometry.fillet_fin_root_crease_run_on COMMAND test_geometry_fillet_f_n fillet_fin_root_crease_run_on)
set_tests_properties(geometry.fillet_fin_root_crease_run_on PROPERTIES TIMEOUT 600)
