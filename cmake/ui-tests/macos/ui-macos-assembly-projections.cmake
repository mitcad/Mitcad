# SPDX-License-Identifier: MIT
# Assembly projections (mitcad#3557, follow-up of mitcad#3496): a part
# edited in place projects its assembly's plate with Link to Assembly,
# Freeze Projection in the MODIFY menu and the context menu, Update Assembly
# Projections in the context menu and the command search, Freeze
# Projection's Undo, Floating and Docked. The shared steps of
# tools/ui-assembly-projections-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-assembly-projections
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-assembly-projections-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-assembly-projections")
  set_tests_properties(app.ui-macos-assembly-projections PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
