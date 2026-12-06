# SPDX-License-Identifier: MIT
# Unfold and Refold of a curved sheet panel (mitcad#3393), with the real
# kernel: tests/sheet_unfold_curved.json converts a quarter tube (an annular
# sector 2 thick, the reported case's panel) to sheet metal, lays its
# cylindrical panel flat with an Unfold whose Fixed Face is the panel and
# whose Bends are empty, cuts a ring of eight evenly spaced circles and a
# Hole through the flat, folds it back with Refold (the cylinder where it
# was, the openings in its Flat Pattern, the volumes twice the developed
# areas), refuses a second Unfold, a Refold with bends and a Refold with
# nothing left open in words, undoes and redoes the Refold, edits the
# pattern earlier in the timeline, refuses an Unfold of a flat face with no
# bends and keeps an ordinary sheet's Unfold and Refold of a bend, and saves
# the design, which tests/sheet_unfold_curved_reopen.json reopens (the same
# sheet, the flat state rolled back to, an earlier Hole edited).
set(mitcad_sheet_unfold_curved "${CMAKE_CURRENT_BINARY_DIR}/sheet_unfold_curved")
file(MAKE_DIRECTORY "${mitcad_sheet_unfold_curved}")
add_test(NAME cli.sheet_unfold_curved
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_unfold_curved.json"
          --save "${mitcad_sheet_unfold_curved}/sheet_unfold_curved.mitcad")
set_tests_properties(cli.sheet_unfold_curved PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_unfold_curved}"
  FIXTURES_SETUP cli_sheet_unfold_curved
  TIMEOUT 300)
add_test(NAME cli.sheet_unfold_curved_reopen
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_unfold_curved_reopen.json"
          --open "${mitcad_sheet_unfold_curved}/sheet_unfold_curved.mitcad")
set_tests_properties(cli.sheet_unfold_curved_reopen PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_unfold_curved}"
  FIXTURES_REQUIRED cli_sheet_unfold_curved
  TIMEOUT 300)
if(WIN32)
  foreach(mitcad_curved_test sheet_unfold_curved sheet_unfold_curved_reopen)
    set_property(TEST cli.${mitcad_curved_test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endforeach()
endif()
