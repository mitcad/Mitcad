# SPDX-License-Identifier: MIT
# Delete Face of a wall of a closed channel on the reported design's own
# stored bodies (mitcad#4226; delete-channel-wall-reported-test.cmake): the
# import writes them with nothing replayed, and test_geometry_loft_shell
# delete_channel_wall makes both deletes on them. Skipped only where no
# folder of `.f3d` designs is given.
if(TARGET test_geometry_loft_shell)
  add_test(NAME cli.delete_channel_wall_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DTEST=$<TARGET_FILE:test_geometry_loft_shell>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/delete-channel-wall-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/delete-channel-wall-reported-test.cmake")
  set_tests_properties(cli.delete_channel_wall_reported PROPERTIES TIMEOUT 300
    SKIP_REGULAR_EXPRESSION "delete channel wall reported: skipped")
  if(WIN32)
    set_property(TEST cli.delete_channel_wall_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
