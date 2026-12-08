# SPDX-License-Identifier: MIT
# The Circular Pattern of the reported vase of GitHub mitcad/Mitcad#1264
# (mitcad#3748, after mitcad#3678), found by its content id in github-1264/
# under MITCAD_MITCAD_REPORTED, with the real kernel
# (circular-pattern-emboss-seam-reported-test.py): Emboss1 and Fillet2 four
# times over 360 degrees about the vase's axis, one copy across the side's
# seam, build with Adjust, Identical and Optimized, in preview and on OK
# and after save and reopen: one solid of four ribs' volume with the
# copies' top faces (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.circular_pattern_emboss_seam_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/circular-pattern-emboss-seam-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/circular-pattern-emboss-seam-reported")
  set_tests_properties(cli.circular_pattern_emboss_seam_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "circular pattern emboss seam reported: skipped")
endif()
