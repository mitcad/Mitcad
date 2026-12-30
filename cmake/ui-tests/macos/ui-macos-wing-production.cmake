# SPDX-License-Identifier: MIT
# What a wing has round its ribs and spars and the list of its parts
# (mitcad#7785): made in the Floating layout, stored ones edited in the Docked
# layout; the shared steps of tools/ui-wing-production-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-wing-production
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wing-production-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-wing-production")
  set_tests_properties(app.ui-macos-wing-production PROPERTIES
    TIMEOUT 280 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
