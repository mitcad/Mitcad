# SPDX-License-Identifier: MIT
# The 45 degree chamfers of two rings on a housing of the reported measures,
# their seams leaning by a rounding error, meshed as the view meshes them: no
# hole, and as asked (W-724, MitCad Cloud report #2791, port patch 8122).
# MITCAD_MESH_TRACE prints each face that fails and each second attempt.
target_sources(test_app_view PRIVATE tests/view_chamfer_rings.cpp)
target_link_libraries(test_app_view PRIVATE mitcad_geometry_io mitcad_geometry TKBO TKPrim TKTopAlgo TKBRep TKG2d)
add_test(NAME app.view_chamfer_rings COMMAND test_app_view view_chamfer_rings)
set_tests_properties(app.view_chamfer_rings PROPERTIES TIMEOUT 120 ENVIRONMENT "MITCAD_MESH_TRACE=1"
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
