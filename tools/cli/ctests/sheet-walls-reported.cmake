# SPDX-License-Identifier: MIT
# Sheet Walls on the reported design of GitHub mitcad/Mitcad#1014
# (mitcad#3376, after mitcad#3088), with the real kernel, found by its
# content id under MITCAD_MITCAD_REPORTED (skipped without it): a sheet
# with a 140 degree flange, mirrored and patterned into one body, whose
# final symmetric Extrude cut, saved before the choice, leaves no sheet and
# warns so, its Flat Pattern saying why in words (mitcad#3729); cut
# Square to Sheet it is one valid sheet whose Flat Pattern holds the
# mirrored and patterned parts (eight bends), also after Recompute All and
# saved and opened again; with Cutter's Walls the Flat Pattern is refused
# and says why (sheet-walls-reported-test.cmake).
add_test(NAME cli.sheet_walls_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sheet-walls-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/sheet-walls-reported-test.cmake")
set_tests_properties(cli.sheet_walls_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "sheet walls reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.sheet_walls_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
