# SPDX-License-Identifier: MIT
# Extrude Cut on a surface body with the real kernel (mitcad#8126, GitHub
# mitcad/Mitcad#2145). tests/cut_surface_8126.json: the reported New Body
# across an open cylinder changed to Cut, its preview, misses, a full cover
# and a shorter extent; tests/cut_surface_reopened_8126.json opens the saved
# design and edits it; tests/cut_surface_scope_8126.json: a surface and a
# solid in one cut's scope, each left out in turn, and a surface left in two
# parts.
set(mitcad_cut_surface "${CMAKE_CURRENT_BINARY_DIR}/cut_surface_8126.mitcad")
add_test(NAME cli.cut_surface_8126
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cut_surface_8126.json" --save "${mitcad_cut_surface}")
set_tests_properties(cli.cut_surface_8126 PROPERTIES FIXTURES_SETUP cli_cut_surface_8126)
add_test(NAME cli.cut_surface_reopened_8126
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cut_surface_reopened_8126.json"
          --open "${mitcad_cut_surface}")
set_tests_properties(cli.cut_surface_reopened_8126 PROPERTIES FIXTURES_REQUIRED cli_cut_surface_8126)
add_test(NAME cli.cut_surface_scope_8126
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cut_surface_scope_8126.json")
if(WIN32)
  foreach(mitcad_cut_surface_test cut_surface_8126 cut_surface_reopened_8126 cut_surface_scope_8126)
    set_property(TEST cli.${mitcad_cut_surface_test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endforeach()
endif()
