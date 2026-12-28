# SPDX-License-Identifier: MIT
# The BUILD tab (mitcad#375) on a library of synthetic parts fetched from
# a local git repository, in three tests that share one script: "first"
# has the first profiles of a new design; the main one a frame of four
# profiles (a bound length), a connector, a panel, a rail with a carriage,
# a mitred end; saved, reopened, the cut list's CSV and PDF; "more" the part
# picker (mitcad#418), the favourites, Shift + click and a profile
# anywhere on a plane.
foreach(mitcad_build_part IN ITEMS first main more)
  set(mitcad_build_test ui-windows-build)
  if(NOT mitcad_build_part STREQUAL "main")
    string(APPEND mitcad_build_test "-${mitcad_build_part}")
  endif()
  add_test(NAME "app.${mitcad_build_test}"
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/${mitcad_build_test}"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>" -Part "${mitcad_build_part}")
  set_tests_properties("app.${mitcad_build_test}" PROPERTIES TIMEOUT 480)
endforeach()
