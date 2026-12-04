# SPDX-License-Identifier: MIT
# The Materials window's classes fold and open by their arrows
# (mitcad#3179, GitHub #938): the shared steps of
# tools/ui-materials-class-fold-test.sh in the Qt frontend: This design's
# FDM Plastics folded, kept across a refresh and a search, opened again.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-materials-class-fold
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-materials-class-fold-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-materials-class-fold")
  set_tests_properties(app.ui-macos-materials-class-fold PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
