# SPDX-License-Identifier: MIT
# Each body its own part of a wood's grain (mitcad#2624, mitcad#3775): the
# counterpart of tools/ui-wood-grain-reported-test.sh in the Qt frontend,
# tools/ui-scripts/wood-grain-reported.mitcad-ui on the reported design of
# the private test files (MITCAD_MITCAD_REPORTED, github-663/), its
# pictures measured by tools/ui-wood-grain-joint.py; skipped without it.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-wood-grain-reported
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wood-grain-reported-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-wood-grain-reported")
  set_tests_properties(app.ui-macos-wood-grain-reported PROPERTIES
    TIMEOUT 1860 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
