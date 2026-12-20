# SPDX-License-Identifier: MIT
# Tube (mitcad#5761): a tube from the Create group placed on XY and edited,
# its volumes, faces and the refusal of a bad Inner Diameter checked; the
# shared steps of tools/ui-primitive-tube-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-primitive-tube
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-primitive-tube-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-primitive-tube")
  set_tests_properties(app.ui-macos-primitive-tube PROPERTIES
    TIMEOUT 180 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
