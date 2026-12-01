# SPDX-License-Identifier: MIT
# A three-lobed body (three domed rods joined) shelled 2 mm inside with its
# flat end open (GitHub #803, mitcad#2699): with sharp corners refused in
# words where the three domes meet (the inside walls there have no point in
# common), built with Rounded; after its valleys are rounded with 5, built
# both ways (a wire gap of 0.14 micrometres in the kernel's wall closed).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_three_lobes.cpp)
add_test(NAME geometry.shell_three_lobes COMMAND test_geometry_loft_shell shell_three_lobes)
set_tests_properties(geometry.shell_three_lobes PROPERTIES TIMEOUT 300)
