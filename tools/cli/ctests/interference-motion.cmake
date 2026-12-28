# SPDX-License-Identifier: MIT
# Interference over a motion with the kernel (mitcad#7238).
# tests/interference_motion.json: an arm that turns past a post, a slide
# past a wall and through a thin sheet between two steps, a hinge's own pin,
# bodies overlapping from the start, a joint that turns and slides, a gear
# link and a motion study of two joints, each against the place known
# beforehand; saved, with the answer of its kept check, run once more by its
# name before the save.
set(interference_motion_design "${CMAKE_CURRENT_BINARY_DIR}/interference-motion.mitcad")
set(interference_motion_query "${CMAKE_CURRENT_BINARY_DIR}/interference-motion-query.json")
set(interference_motion_answer "${CMAKE_CURRENT_BINARY_DIR}/interference-motion-answer.json")
file(CONFIGURE OUTPUT "${interference_motion_query}"
     CONTENT "{\"query\": \"interference\", \"name\": \"Swing\"}\n" @ONLY)
add_test(NAME cli.interference_motion
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/interference_motion.json"
          --query "${interference_motion_query}" "${interference_motion_answer}"
          --save "${interference_motion_design}")
set_tests_properties(cli.interference_motion PROPERTIES TIMEOUT 100 FIXTURES_SETUP cli_interference_motion)
# The check of that answer, with the state of the design it was run on, kept
# in the design opened anew, saved and opened again: not told as changed
# until another joint moves (mitcad#7382), and run again by its name
# (interference-motion-reopened-test.cmake).
add_test(NAME cli.interference_motion_reopened
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DDESIGN=${interference_motion_design}" "-DANSWER=${interference_motion_answer}"
          "-DSCRIPT=${CMAKE_CURRENT_SOURCE_DIR}/tests/opened-design/interference_motion_reopened.json"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/interference-motion-reopened"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/interference-motion-reopened-test.cmake")
set_tests_properties(cli.interference_motion_reopened PROPERTIES TIMEOUT 100
  FIXTURES_REQUIRED cli_interference_motion)
# An assembly of 100 bodies with one swinging arm, a whole turn and a clear
# part of it.
add_test(NAME cli.interference_motion_100
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/interference_motion_100.json")
set_tests_properties(cli.interference_motion_100 PROPERTIES TIMEOUT 100)
