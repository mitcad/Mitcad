# SPDX-License-Identifier: MIT
# Assembly drags on the reported design of GitHub mitcad/Mitcad#1126
# (mitcad#3345, mitcad#3473) under MITCAD_MITCAD_REPORTED in github-1126/:
# the reporter's file and the rebuilt design refuse the drag's previews and
# its release naming the slider, nothing moved; the reporter's two scripts
# fail on that refusal instead of seeing the jump and the snap-back
# (drag-snap-back-reported-test.cmake; skipped without the files).
add_test(NAME cli.drag_snap_back_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drag-snap-back-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/drag-snap-back-reported-test.cmake")
set_tests_properties(cli.drag_snap_back_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "drag snap back reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.drag_snap_back_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
