# SPDX-License-Identifier: MIT
# Sketch interop of 2D drafting (mitcad#4754): the shared steps of
# tools/ui-drafting-sketch-interop-test.sh in the Qt frontend: a sketch's
# line pasted by a drawing's PasteClip, a drawing's circle pasted by the
# sketch's Paste.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-sketch-interop
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-sketch-interop-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-sketch-interop")
  set_tests_properties(app.ui-macos-drafting-sketch-interop PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
