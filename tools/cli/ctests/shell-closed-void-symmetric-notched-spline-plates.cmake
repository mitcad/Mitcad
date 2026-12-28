# SPDX-License-Identifier: MIT
# A closed Shell 0.24 inside of the stress items' notched spline plate, its
# outline the sketch's closed fitted spline symmetric about the notch, with a
# hole at the top's centre and, on a second plate, a cross bore under the
# top (mitcad#4424, second round): each one body with a closed void, the
# cavity's volume as computed from the outline
# (tests/shell_closed_void_symmetric_notched_spline_plates.json).
# The geometry kernel's own wall of the second plate runs through the void's
# floor and is refused, so its Shell builds the cavity as well (mitcad#6761):
# the time of each step stands in the test's log (mitcad#7469).
add_test(NAME cli.shell_closed_void_symmetric_notched_spline_plates
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_closed_void_symmetric_notched_spline_plates.json")
set_tests_properties(cli.shell_closed_void_symmetric_notched_spline_plates PROPERTIES
  TIMEOUT 600 ENVIRONMENT "MITCAD_STEP_TIMES=1;MITCAD_LOG_TIMING=1")
