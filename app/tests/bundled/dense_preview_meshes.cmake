# SPDX-License-Identifier: MIT
# A preview of a body with thousands of faces meshed once (mitcad#6402):
# without stand-ins, which the refinement would mesh and the view draw again.
target_sources(test_app_view PRIVATE tests/dense_preview_meshes.cpp framework/DisplayMeshes.cpp)
target_link_libraries(test_app_view PRIVATE Qt6::Core mitcad_ffi mitcad_geometry mitcad_geometry_io
  TKMesh TKPrim TKTopAlgo TKBRep)
add_test(NAME app.dense_preview_meshes COMMAND test_app_view dense_preview_meshes)
set_tests_properties(app.dense_preview_meshes PROPERTIES TIMEOUT 60
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
