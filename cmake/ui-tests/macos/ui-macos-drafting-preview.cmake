# SPDX-License-Identifier: MIT
# Live previews of the 2D drafting commands (mitcad#5542): the shared steps
# of tools/ui-drafting-preview-test.sh in the Qt frontend: the pointer moved
# during Line, Circle, Move and a Linear dimension, each preview read from
# the drawing area's log.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-preview
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-preview-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-preview")
  set_tests_properties(app.ui-macos-drafting-preview PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
