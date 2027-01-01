# SPDX-License-Identifier: MIT
# A fillet or chamfer up to 0.1 % larger than fits is refused with the size
# that fits, never built smaller than asked: a block of 20 rounded on all its
# edges and a cylinder's rim of radius 10, at 10.01 and at 10 (mitcad#8032).
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_larger_than_fits.cpp)
add_test(NAME geometry.fillet_larger_than_fits COMMAND test_geometry_fillet_f_n fillet_larger_than_fits)
