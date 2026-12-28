# SPDX-License-Identifier: MIT
# Three mounts one Mount Component panel made with Shift + click as one cell
# of the timeline (mitcad#7328): the shared steps of
# tools/ui-scripts/timeline-mount-series.mitcad-ui in the Qt frontend, on
# the Mount Component test's design and synthetic library.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-timeline-mount-series
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-timeline-mount-cell-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-timeline-mount-series"
            timeline-mount-series)
  set_tests_properties(app.ui-macos-timeline-mount-series PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
