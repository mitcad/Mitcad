# SPDX-License-Identifier: MIT
# The stages of a sheet part's folding (mitcad#6759, the sheet_folding
# query) with the real kernel. tests/sheet_folding.json: an L, a box with
# relieved corners and a channel whose lips cross, at 0 and 100 percent
# against the Flat Pattern and the body, between them by a percentage, a
# fold's angle and all at once, the first collision in one Bend Order and
# none in another, and the refusals in words. tests/sheet_folding_box.json:
# a board carton of twelve creases, its finished stage the body's volume and
# its flat one the blank's.
foreach(mitcad_folding_test sheet_folding sheet_folding_box)
  add_test(NAME cli.${mitcad_folding_test}
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${mitcad_folding_test}.json")
  set_tests_properties(cli.${mitcad_folding_test} PROPERTIES TIMEOUT 100)
  if(WIN32)
    set_property(TEST cli.${mitcad_folding_test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endforeach()
