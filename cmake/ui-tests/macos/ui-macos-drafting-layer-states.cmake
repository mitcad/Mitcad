# SPDX-License-Identifier: MIT
# Layer merge, delete and layer states of 2D drafting (mitcad#5224): the
# shared steps of tools/ui-drafting-layer-states-test.sh in the Qt
# frontend: Merge Layers…, Delete Layer with its entities moved, a layer
# state saved and restored on the drafting command line.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-layer-states
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-layer-states-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-layer-states")
  set_tests_properties(app.ui-macos-drafting-layer-states PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
