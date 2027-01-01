# SPDX-License-Identifier: MIT
# The view's meshes of a revolved base whose outer rim has a 1 mm round
# (mitcad#8056, MitCad Cloud report #2755): every face has triangles in the
# Fillet's preview, its refinement, the commit, after Recompute All and opened
# again, and the base stays one valid closed solid. The design comes from the
# report's archive (tests/rim-round-reported-test.cmake); skipped without
# `cloud-2755/` under MITCAD_MITCAD_REPORTED.
target_sources(test_app_view PRIVATE tests/rim_round_reported.cpp framework/DisplayMeshes.cpp)
target_link_libraries(test_app_view PRIVATE Qt6::Core mitcad_ffi mitcad_geometry mitcad_geometry_io
  TKMesh TKTopAlgo TKBRep)
add_test(NAME app.rim_round_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_app_view>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/rim-round-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/rim-round-reported-test.cmake")
set_tests_properties(app.rim_round_reported PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_RESULT_STORE=off;MITCAD_MESH_TRACE=1;MITCAD_DRESSUP_TRACE=contours"
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>"
  SKIP_REGULAR_EXPRESSION "rim round reported: skipped")
