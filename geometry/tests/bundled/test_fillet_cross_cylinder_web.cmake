# SPDX-License-Identifier: MIT
# Two bosses joined by a waisted web with a rounded rim, a cylinder across
# the web touching its top (GitHub #1421, mitcad#4091): the cylinder's
# junction with the web rounded on either side, picked by any of its
# edges, one valid closed solid whose rounding faces stay within their
# reach of the junction, the material added the same by symmetry; with the
# cylinder touching the bottom too, refused in words or built without a
# flap. `--probe` sweeps the rim's and the rounding's radii, with the
# kernel's fillet alone beside MitCad's.
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_cross_cylinder_web.cpp)
add_test(NAME geometry.fillet_cross_cylinder_web COMMAND test_geometry_fillet_a_e fillet_cross_cylinder_web)
set_tests_properties(geometry.fillet_cross_cylinder_web PROPERTIES TIMEOUT 600)
