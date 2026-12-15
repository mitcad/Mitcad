# SPDX-License-Identifier: MIT
# Chamfer and Fillet on the rim of the refolded sheet part of GitHub
# mitcad/Mitcad#1300 (mitcad#3743), found by its content id in github-1300/
# under MITCAD_MITCAD_REPORTED, with the real kernel
# (sheet-rim-dressup-reported-test.py): the sloping wall's and its upper
# bend's outer rim, picked by geometry, chamfered and rounded 0.5 mm with
# Tangent Chain on (the whole chain) and off (the two picks only), each
# previewed, committed, saved and reopened; a 10 mm rounding of the 2 mm
# sheet refused in words with its places (skipped without the design).
# Each part a ctest of its own (cli.sheet_rim_dressup_reported.<part>,
# mitcad#4858), its own work folder, so that they run beside each other;
# Tangent Chain off's Chamfer and Fillet each alone (chamfer_picks,
# fillet_picks, mitcad#4915: as one part they took up to 327 s).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(rim_part IN ITEMS chain chamfer-picks fillet-picks too-big)
    string(REPLACE "-" "_" rim_test "${rim_part}")
    add_test(NAME cli.sheet_rim_dressup_reported.${rim_test}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-rim-dressup-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>" --part ${rim_part}
              --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-rim-dressup-reported-${rim_part}")
    set_tests_properties(cli.sheet_rim_dressup_reported.${rim_test} PROPERTIES TIMEOUT 1200
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "sheet rim dressup reported: skipped")
  endforeach()
endif()
