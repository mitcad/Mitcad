# SPDX-License-Identifier: MIT
# Renamed construction axes (mitcad#3976;
# f3d-construction-names-test.cmake), found by their content id in
# MITCAD_F3D_MODELS (planes and points take their names the same way): each
# comes in with the name its own object keeps, not
# its default name; skipped without the designs.
foreach(variant IN ITEMS axes)
  add_test(NAME cli.f3d_construction_names_${variant}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DVARIANT=${variant}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-construction-names-test.cmake")
  set_tests_properties(cli.f3d_construction_names_${variant} PROPERTIES TIMEOUT 300
    SKIP_REGULAR_EXPRESSION "construction names ${variant}: skipped")
endforeach()
