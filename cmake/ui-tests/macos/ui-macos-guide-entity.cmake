# SPDX-License-Identifier: MIT
# A tutorial's guide step on an exact entity of the design (mitcad#3254):
# the shared steps of tools/ui-guide-entity-test.sh and
# tools/ui-windows-guide-entity-test.ps1 in the Qt frontend: the
# rectangle's right side outlined through a zoom and turns, its other sides
# mismatches, a missing entity reported.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-guide-entity
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-guide-entity-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-guide-entity")
  set_tests_properties(app.ui-macos-guide-entity PROPERTIES
    TIMEOUT 240 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
