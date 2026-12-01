# SPDX-License-Identifier: MIT
# Combine of two spline revolves on perpendicular axes (mitcad#2860, GitHub
# mitcad/Mitcad#914): Join, Cut and Intersect of the reporter's two bowls,
# whose walls cross on a loop through both apexes and the point where their
# rims touch; each one valid closed solid of the expected volume whose faces
# all mesh, or (while the geometry kernel does not find where the walls
# cross) a refusal in words, never a wrong body. `--probe` prints the section, the kernel's own operations and
# the faces the checker or the mesher fails on.
target_sources(test_geometry_booleans PRIVATE tests/test_perpendicular_revolve_combine.cpp)
target_link_libraries(test_geometry_booleans PRIVATE mitcad_geometry_io)
add_test(NAME geometry.perpendicular_revolve_combine COMMAND test_geometry_booleans perpendicular_revolve_combine)
set_tests_properties(geometry.perpendicular_revolve_combine PROPERTIES TIMEOUT 300)
