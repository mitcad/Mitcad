# SPDX-License-Identifier: MIT
# A sketch's construction geometry through a drawing and back
# (mitcad#5190): the shared steps of
# tools/ui-drafting-sketch-construction-test.sh in the Qt frontend: a
# drawing's copy of a sketch's construction line and center line pasted by
# the sketch's Paste as a construction line and a center line.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-sketch-construction
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-sketch-construction-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-sketch-construction")
  set_tests_properties(app.ui-macos-drafting-sketch-construction PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
