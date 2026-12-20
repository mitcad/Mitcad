# SPDX-License-Identifier: MIT
# Each body its own part of a wood's grain (mitcad#2624, mitcad#3775): the
# counterpart of tools/ui-wood-grain-reported-test.sh in the build VM,
# tools/ui-scripts/wood-grain-reported.mitcad-ui on the reported design of
# the private test files (MITCAD_MITCAD_REPORTED, github-663/), its
# pictures measured by tools/ui-wood-grain-joint.py; skipped without it.
# Needs Python for the measurement.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME app.ui-windows-wood-grain-reported
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-grain-reported-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Python "${Python3_EXECUTABLE}"
            -Out "${CMAKE_BINARY_DIR}/ui-windows-wood-grain-reported"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-windows-wood-grain-reported PROPERTIES
    TIMEOUT 1500 SKIP_RETURN_CODE 77)
endif()
