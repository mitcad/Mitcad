# SPDX-License-Identifier: MIT
# The opening of a raised letter "o" imported from a STEP file shows what is
# behind it, shaded and with the letter selected, at three zoom levels,
# Floating and Docked (mitcad#7291): the shared steps of
# tools/ui-letter-opening-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET test_exchange AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-letter-opening
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-letter-opening-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:test_exchange>"
            "${CMAKE_BINARY_DIR}/ui-macos-letter-opening")
  set_tests_properties(app.ui-macos-letter-opening PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
