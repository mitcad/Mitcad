# SPDX-License-Identifier: MIT
# Fillet on a gear's end face (mitcad#5452, MitCad Cloud report #2086): a
# spur gear of module 1.5 and 34 teeth, its end face picked whole and
# rounded 1 mm, then a second gear's start face the same, with the same
# volume (tests/gear_end_face_fillet.json).
#
# A known failure (development.md, "Known failures in geometry tests"):
# the rounding runs minutes (the reported design's first end face took
# 190 s, its second one reached the kernel's 300 s limit), and the cause is
# not yet found (mitcad#5452's kernel part). The test runs with a kernel
# time limit of 30 s and passes while Fillet1 is given up at that limit;
# once the rounding finishes within it, Fillet1's expectation passes, the
# message is missing and the test fails as an unexpected pass: the change
# that fixes the rounding then drops the PASS_REGULAR_EXPRESSION and the
# time limit here, so that the whole script's expectations decide.
add_test(NAME cli.gear_end_face_fillet
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/gear_end_face_fillet.json")
set_tests_properties(cli.gear_end_face_fillet PROPERTIES TIMEOUT 180
  ENVIRONMENT "MITCAD_KERNEL_TIME_LIMIT=30"
  PASS_REGULAR_EXPRESSION "Fillet1 to be ok, got error .*did not finish within 30 s")
