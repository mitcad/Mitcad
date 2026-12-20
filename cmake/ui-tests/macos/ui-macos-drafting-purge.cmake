# SPDX-License-Identifier: MIT
# Purge, Audit and Overkill of 2D drafting (mitcad#4757): the shared steps
# of tools/ui-drafting-purge-test.sh in the Qt frontend: an unused layer
# purged, the drawing audited, two overlapping lines combined.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-purge
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-purge-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-purge")
  set_tests_properties(app.ui-macos-drafting-purge PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
