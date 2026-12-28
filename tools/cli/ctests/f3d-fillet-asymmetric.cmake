# SPDX-License-Identifier: MIT
# The reference asymmetric fillet, flipped (mitcad#3922;
# f3d-fillet-asymmetric-test.cmake), found by its content id in
# MITCAD_F3D_MODELS: every item parametric with its inputs read, the
# rounding the conic of the stored body on the faces the file puts its
# offsets on; skipped without the designs.
foreach(variant IN ITEMS flipped)
  add_test(NAME cli.f3d_fillet_asymmetric_${variant}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DVARIANT=${variant}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-fillet-asymmetric-test.cmake")
  set_tests_properties(cli.f3d_fillet_asymmetric_${variant} PROPERTIES TIMEOUT 300
    SKIP_REGULAR_EXPRESSION "asymmetric fillet ${variant}: skipped")
endforeach()
