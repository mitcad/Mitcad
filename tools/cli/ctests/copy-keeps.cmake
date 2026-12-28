# SPDX-License-Identifier: MIT
# Insert Component as a copy keeps the source's body names, the pieces of a
# split body with their looks and later features, and what is drawn on the
# components (mitcad#6935), with the real kernel:
# tests/copy_keeps_source.json saves the design, copy_keeps_insert.json
# inserts it into an empty one, copy_keeps_reopened.json opens that again.
set(mitcad_copy_keeps "${CMAKE_CURRENT_BINARY_DIR}/copy_keeps")
file(MAKE_DIRECTORY "${mitcad_copy_keeps}")
add_test(NAME cli.copy_keeps_source
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/copy_keeps_source.json"
          --save "${mitcad_copy_keeps}/kept.mitcad")
set_tests_properties(cli.copy_keeps_source PROPERTIES
  FIXTURES_SETUP cli_copy_keeps_source TIMEOUT 100)
add_test(NAME cli.copy_keeps_insert
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/copy_keeps_insert.json"
          --save "${mitcad_copy_keeps}/holder.mitcad")
set_tests_properties(cli.copy_keeps_insert PROPERTIES
  WORKING_DIRECTORY "${mitcad_copy_keeps}"
  FIXTURES_REQUIRED cli_copy_keeps_source FIXTURES_SETUP cli_copy_keeps_holder TIMEOUT 100)
add_test(NAME cli.copy_keeps_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/copy_keeps_reopened.json"
          --open "${mitcad_copy_keeps}/holder.mitcad")
set_tests_properties(cli.copy_keeps_reopened PROPERTIES
  FIXTURES_REQUIRED cli_copy_keeps_holder TIMEOUT 100)
if(WIN32)
  foreach(mitcad_copy_keeps_test copy_keeps_source copy_keeps_insert copy_keeps_reopened)
    set_property(TEST cli.${mitcad_copy_keeps_test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endforeach()
endif()
