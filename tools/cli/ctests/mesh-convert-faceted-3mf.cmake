# SPDX-License-Identifier: MIT
# Convert Mesh's Faceted solid of a design written to a 3MF file and read
# back (GitHub mitcad/Mitcad#1309, mitcad#3845), with the real kernel at the
# panel's defaults: a block with narrow and shallow regions (rounded top
# edges, a small hole, a narrow slot, a shallow dimple) converts from its
# 3MF mesh and from its STL mesh to valid closed solids with the design's
# volume; an open mesh is refused in words and stays as it was
# (tests/mesh_convert_faceted_3mf.json).
set(mitcad_mesh_convert_faceted_3mf "${CMAKE_CURRENT_BINARY_DIR}/mesh-convert-faceted-3mf")
file(MAKE_DIRECTORY "${mitcad_mesh_convert_faceted_3mf}")
add_test(NAME cli.mesh_convert_faceted_3mf
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/mesh_convert_faceted_3mf.json")
set_tests_properties(cli.mesh_convert_faceted_3mf PROPERTIES
  WORKING_DIRECTORY "${mitcad_mesh_convert_faceted_3mf}")
