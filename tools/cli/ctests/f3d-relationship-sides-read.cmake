# SPDX-License-Identifier: MIT
# Relationship sides read from the file's own references (mitcad#4985;
# f3d-relationship-sides-read-test.cmake): two versions of one design of
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS found by their content ids, whose
# two relationship items come in parametric with their inputs read; skipped
# without the design.
foreach(variant IN ITEMS de7b8b9d a9e82a9a)
  add_test(NAME cli.f3d_relationship_sides_read_${variant}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DVARIANT=${variant}"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-relationship-sides-read-test.cmake")
  set_tests_properties(cli.f3d_relationship_sides_read_${variant} PROPERTIES TIMEOUT 1200
    SKIP_REGULAR_EXPRESSION "f3d relationship sides read ${variant}: skipped")
endforeach()
