# SPDX-License-Identifier: MIT
# Edit Parameters' Expression and Value cells without the unit the Unit
# column says (mitcad#2672): the shared steps of
# tools/ui-parameters-shown-units-test.sh in the Qt frontend, a saved bare
# 10 and a saved 10 mm both showing 10, 1 in with its unit, Edit Formula…
# and the cell's editor with the expression as saved.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-parameters-shown-units
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-parameters-shown-units-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-parameters-shown-units")
  set_tests_properties(app.ui-macos-parameters-shown-units PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
