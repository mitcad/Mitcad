# SPDX-License-Identifier: MIT
# A thin Pipe along a Projected Curve meshes on its surface (mitcad#8095,
# GitHub mitcad/Mitcad#2142; pipe-projected-curve-mesh-test.py): the
# reporter's commands on the real kernel, the pipe's STL at low, medium and
# high within the preset's deviation of the curve at the pipe's radius and
# holding its volume, and its wall's meshes in both of the view's tiers
# (mesh-compare) on the surface and within the face bound.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.pipe_projected_curve_mesh
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/pipe-projected-curve-mesh-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/pipe-projected-curve-mesh")
  set_tests_properties(cli.pipe_projected_curve_mesh PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
