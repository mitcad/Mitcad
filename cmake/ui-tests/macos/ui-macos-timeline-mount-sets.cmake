# SPDX-License-Identifier: MIT
# Five mounts made by Count as one cell of the timeline (mitcad#7328): the
# shared steps of tools/ui-scripts/timeline-mount-sets.mitcad-ui in the Qt
# frontend, on the Mount Component test's design and synthetic library.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-timeline-mount-sets
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-timeline-mount-cell-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-timeline-mount-sets"
            timeline-mount-sets)
  set_tests_properties(app.ui-macos-timeline-mount-sets PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
