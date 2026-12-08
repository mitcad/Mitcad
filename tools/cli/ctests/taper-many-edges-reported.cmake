# SPDX-License-Identifier: MIT
# Tapered Extrudes of the reported outlines of GitHub mitcad/Mitcad#811
# and #928 (mitcad#2881), found by their content id in github-811/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (taper-many-edges-reported-test.py): two outlines of about 300 segments
# each at 10 mm and 1 degree, two valid solids; one outline and both at
# 100 mm, where the taper's walls meet, each previewed and added, valid
# solids or the taper's error in words, mitcad-cli going on (skipped
# without the design). The 100 mm cases take minutes.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.taper_many_edges_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/taper-many-edges-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/taper-many-edges-reported")
  set_tests_properties(cli.taper_many_edges_reported PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "taper many edges reported: skipped")
endif()
