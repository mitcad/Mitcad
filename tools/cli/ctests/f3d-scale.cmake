# SPDX-License-Identifier: MIT
# The reference scales of bodies (mitcad#3935; f3d-scale-test.cmake), found by
# their content ids in MITCAD_F3D_MODELS: uniform about the origin, along the
# axes, and about a construction point; every item parametric with its
# inputs read and the cube's scaled volume; skipped without the designs.
foreach(variant IN ITEMS uniform axes point)
  add_test(NAME cli.f3d_scale_${variant}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DVARIANT=${variant}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-scale-test.cmake")
  set_tests_properties(cli.f3d_scale_${variant} PROPERTIES TIMEOUT 300
    SKIP_REGULAR_EXPRESSION "scale ${variant}: skipped")
endforeach()
