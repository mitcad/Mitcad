# SPDX-License-Identifier: MIT
# Two roundings of a plate's side face wider than half its thickness meet on
# its middle line at every radius, continuous from 0.9 to 3; the contact line
# asked for (the .f3d import's) keeps 0016's ride, also through an edit
# (mitcad#5622); two sides in Fillets of their own build with Tangent Chain
# off, a crease at the corner, and on, a ball's corner (mitcad#6213).
add_test(NAME cli.fillet_narrow_strip_middle_line
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_narrow_strip_middle_line.json")
set_tests_properties(cli.fillet_narrow_strip_middle_line PROPERTIES TIMEOUT 300)
if(WIN32)
  set_property(TEST cli.fillet_narrow_strip_middle_line APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
