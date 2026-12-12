# SPDX-License-Identifier: MIT
# A design's mesh body imported with OCCT (mitcad#1366, mitcad#1376) on the
# synthetic design of mitcad_f3d::testmeshes: with the timeline (the item a
# base feature of the mesh body, parametric) and as the stored bodies
# alone (the report, the appearance's parameters, one undo step, the text);
# the body a mesh of its four triangles where the file places it, with its
# material and appearance. Moved from the bridges' Rust tests, which never
# ran (mitcad#4444). One ctest per part; the file goes to the build
# directory.
target_sources(test_core_bridge PRIVATE tests/test_f3d_mesh_bodies.cpp)
foreach(part IN ITEMS timeline bodies)
  add_test(NAME core.f3d_mesh_bodies.${part}
           COMMAND test_core_bridge f3d_mesh_bodies ${part} "${CMAKE_CURRENT_BINARY_DIR}/f3d-mesh-bodies/${part}")
  set_tests_properties(core.f3d_mesh_bodies.${part} PROPERTIES TIMEOUT 300)
endforeach()
