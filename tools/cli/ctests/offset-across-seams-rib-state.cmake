# SPDX-License-Identifier: MIT
# Offset Face across seams on a reported plate's stored body (mitcad#4974;
# offset-across-seams-rib-state-test.cmake), the design found by its content
# id in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS: the stored bodies before
# its offset of the rib's ten faces written by the import with nothing
# replayed (mitcad#6053), the probe of test_geometry_booleans
# offset_face_across_seams_state_case writing that test's case from it, and
# the test on the case (the faces moved by -0.1 without the tangent
# chain lose the cells' volume); skipped without the design.
if(TARGET test_geometry_booleans)
  add_test(NAME cli.offset_across_seams_rib_state
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DTEST=$<TARGET_FILE:test_geometry_booleans>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/offset-across-seams-rib-state"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/offset-across-seams-rib-state-test.cmake")
  set_tests_properties(cli.offset_across_seams_rib_state PROPERTIES TIMEOUT 1800
    SKIP_REGULAR_EXPRESSION "offset across seams rib state: skipped")
  if(WIN32)
    set_property(TEST cli.offset_across_seams_rib_state APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
