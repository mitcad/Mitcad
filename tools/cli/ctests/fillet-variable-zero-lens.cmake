# SPDX-License-Identifier: MIT
# A Variable Fillet 0 -> 1 -> 0 mm along a pointed oval's curved edge
# (mitcad#3850, follow-up of mitcad#3798; MitCad Cloud report #1383 rebuilt
# from its screenshot), with the real kernel: tests/fillet_variable_zero_lens.json
# builds the plate with the oval (Sketch2, SplitFace1, Extrude2), previews
# and adds the fillet on the oval's 33.9296 mm edge, edits its End Radius and
# saves the design, which the test files keep as the reported case
# (mitcad-reported/cloud-1383/); tests/fillet_variable_zero_lens_reopen.json
# opens it again: the fillet recomputes as saved and after End Radius edits.
set(mitcad_fillet_variable_zero_lens "${CMAKE_CURRENT_BINARY_DIR}/fillet_variable_zero_lens")
file(MAKE_DIRECTORY "${mitcad_fillet_variable_zero_lens}")
add_test(NAME cli.fillet_variable_zero_lens
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_variable_zero_lens.json"
          --save "${mitcad_fillet_variable_zero_lens}/fillet_variable_zero_lens.mitcad")
set_tests_properties(cli.fillet_variable_zero_lens PROPERTIES
  WORKING_DIRECTORY "${mitcad_fillet_variable_zero_lens}"
  FIXTURES_SETUP cli_fillet_variable_zero_lens TIMEOUT 300)
add_test(NAME cli.fillet_variable_zero_lens_reopen
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_variable_zero_lens_reopen.json"
          --open "${mitcad_fillet_variable_zero_lens}/fillet_variable_zero_lens.mitcad")
set_tests_properties(cli.fillet_variable_zero_lens_reopen PROPERTIES
  WORKING_DIRECTORY "${mitcad_fillet_variable_zero_lens}"
  FIXTURES_REQUIRED cli_fillet_variable_zero_lens TIMEOUT 300)
if(WIN32)
  foreach(mitcad_lens_test fillet_variable_zero_lens fillet_variable_zero_lens_reopen)
    set_property(TEST cli.${mitcad_lens_test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endforeach()
endif()
