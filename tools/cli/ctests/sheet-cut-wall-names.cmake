# SPDX-License-Identifier: MIT
# A projected rim of a hole an Extrude Cut made in a sheet and a joint origin
# on it hold when a Sheet Cut before them builds the sheet again, and when that
# Sheet Cut is suppressed or deleted (mitcad#7447), and so do the colours of
# the holes' walls (mitcad#7450), a print bed face on one through Copy and
# Paste, and a thread on one through joins and an uneven scale (mitcad#7782);
# also of a window cut across a bend, in the panel and in the bend (mitcad#7766);
# hole callouts on one, tapped holes through a join, and a sheet joined with
# its mirrored copy (mitcad#7790); and the same on a mirrored copy that a
# Sheet Cut builds again or that is made of a sheet built again (mitcad#7797);
# and a print appearance and a print bed face through Save Component as Design
# (mitcad#7884), also of bodies made in the component and of a copy of a copy
# (mitcad#7885); and which holes' walls the print appearance leaves out as
# threaded (mitcad#7886, sheet-cut-wall-names-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_cut_wall_names
    COMMAND "${Python3_EXECUTABLE}"
            "${CMAKE_CURRENT_SOURCE_DIR}/sheet-cut-wall-names-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-cut-wall-names")
  set_tests_properties(cli.sheet_cut_wall_names PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
