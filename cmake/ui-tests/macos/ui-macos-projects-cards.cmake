# SPDX-License-Identifier: MIT
# Projects/Browser stacking uses the native cards' actual bounds (mitcad#681):
# one project at scale 2 in each layout, on the desktop for the window
# server's own bounds and glass. The script runs the other counts, scales
# and the dark appearance by hand.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  foreach(mitcad_project_chrome IN ITEMS floating docked)
    set(mitcad_project_case "1-${mitcad_project_chrome}-2x-light")
    add_test(NAME "app.ui-macos-projects-cards-${mitcad_project_case}"
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-projects-cards-test.sh"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-macos-projects-cards/${mitcad_project_case}"
              1 "${mitcad_project_chrome}" 2 light)
    set_tests_properties("app.ui-macos-projects-cards-${mitcad_project_case}" PROPERTIES
      TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
  endforeach()
endif()
