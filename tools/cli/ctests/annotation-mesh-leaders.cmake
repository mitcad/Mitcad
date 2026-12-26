# SPDX-License-Identifier: MIT
# The arrows of notes on a mesh body that changes (mitcad#6849): at the
# nearest point of its triangles as they are now, through the OCCT kernel;
# broken where the mesh is gone. Writes its STL file to its own working
# directory.
set(annotation_mesh_leaders "${CMAKE_CURRENT_BINARY_DIR}/annotation-mesh-leaders")
file(MAKE_DIRECTORY "${annotation_mesh_leaders}")
add_test(NAME cli.annotation_mesh_leaders
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/annotation_mesh_leaders.json")
set_tests_properties(cli.annotation_mesh_leaders PROPERTIES WORKING_DIRECTORY "${annotation_mesh_leaders}")
