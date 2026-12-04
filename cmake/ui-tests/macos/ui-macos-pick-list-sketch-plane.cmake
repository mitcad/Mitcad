# SPDX-License-Identifier: MIT
# A plane chosen from the view's pick list while Create Sketch and Create
# 3D Sketch wait for one (mitcad#3340): the shared steps of
# tools/ui-pick-list-sketch-plane-test.sh in the Qt frontend, Floating and
# Docked: the listed plane behind a face, opaque or Transparent, starts one
# sketch on it, the face's row one on the face.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-pick-list-sketch-plane
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-pick-list-sketch-plane-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-pick-list-sketch-plane")
  set_tests_properties(app.ui-macos-pick-list-sketch-plane PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
