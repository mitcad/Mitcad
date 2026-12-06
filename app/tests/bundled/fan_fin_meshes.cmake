# SPDX-License-Identifier: MIT
# The view's meshes at a compressor fan's fin roots (mitcad#3522, follow-up
# of mitcad#3490, MitCad Cloud report #1190): the case rebuilt from the
# report's commands (a revolved base with a concave round, a revolved fin
# joined to it, a Circular Pattern of the fin), its faces meeting along
# every edge after each command, the pattern's preview, a fresh open,
# Recompute All, commits of the pattern and a reopen with the display
# cache. The rebuilt design stays in the test's folder
# (fan-fin-meshes/fan-fins-rebuilt.mitcad). MITCAD_MESH_TRACE logs each
# meshing's kept and meshed faces.
target_sources(test_app_view PRIVATE tests/fan_fin_meshes.cpp framework/DisplayMeshes.cpp)
target_link_libraries(test_app_view PRIVATE Qt6::Core mitcad_ffi mitcad_geometry mitcad_geometry_io
  TKMesh TKTopAlgo TKBRep)
add_test(NAME app.fan_fin_meshes COMMAND test_app_view fan_fin_meshes "${CMAKE_CURRENT_BINARY_DIR}/fan-fin-meshes")
set_tests_properties(app.fan_fin_meshes PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_RESULT_STORE=off;MITCAD_MESH_TRACE=1"
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
