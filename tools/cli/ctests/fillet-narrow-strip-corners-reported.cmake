# SPDX-License-Identifier: MIT
# GitHub #1768's designs (mitcad#5622), the archive under
# MITCAD_MITCAD_REPORTED in github-1768/: eight plates 40 x 20 x 2, each with
# one fillet of radius 2 (the middle line, the corner rule, or a refusal in
# words with the largest radius that fits) and the same with 0.9 (ordinary
# roundings) (fillet-narrow-strip-corners-reported-test.cmake; skipped
# without the designs; the synthetic plates are geometry.fillet_narrow_strip_corners).
add_test(NAME cli.fillet_narrow_strip_corners_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-narrow-strip-corners-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-narrow-strip-corners-reported-test.cmake")
set_tests_properties(cli.fillet_narrow_strip_corners_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "fillet narrow strip corners reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.fillet_narrow_strip_corners_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
