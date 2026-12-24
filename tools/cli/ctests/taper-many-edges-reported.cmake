# SPDX-License-Identifier: MIT
# Tapered Extrudes of the reported outlines of GitHub mitcad/Mitcad#811
# and #928 (mitcad#2881), found by their content id in github-811/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (taper-many-edges-reported-test.py): two outlines of about 300 segments
# each at 10 mm and 1 degree, two valid solids; one outline and both at
# 100 mm, where the outlines' corner reliefs close just before the far end,
# each previewed and added, valid solids of the section's area integrated
# over the height (mitcad#5995; skipped without the design). Each case is a
# ctest of its own (cli.taper_many_edges_reported.<case>, mitcad#4858), its
# own work folder, so that the three run beside each other.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(taper_case IN ITEMS control upper both)
    add_test(NAME cli.taper_many_edges_reported.${taper_case}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/taper-many-edges-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>" --case ${taper_case}
              --work "${CMAKE_CURRENT_BINARY_DIR}/taper-many-edges-reported-${taper_case}")
    set_tests_properties(cli.taper_many_edges_reported.${taper_case} PROPERTIES TIMEOUT 1800
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "taper many edges reported: skipped")
  endforeach()
endif()
