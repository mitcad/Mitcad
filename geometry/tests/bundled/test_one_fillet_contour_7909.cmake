# SPDX-License-Identifier: MIT
# Whether a fillet of any one of some edges is the fillet of them all, told
# from the chains and the kernel's contours without a rounding (mitcad#7909,
# GitHub #2099).
target_sources(test_geometry_chamfer PRIVATE tests/test_one_fillet_contour_7909.cpp)
add_test(NAME geometry.one_fillet_contour_7909 COMMAND test_geometry_chamfer one_fillet_contour_7909)
set_tests_properties(geometry.one_fillet_contour_7909 PROPERTIES TIMEOUT 60)
