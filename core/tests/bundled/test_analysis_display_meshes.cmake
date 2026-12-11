# SPDX-License-Identifier: MIT
# Points inside and boundary distances of a body with display meshes
# (mitcad#4310): a 100 mm cylinder and a cone frustum meshed as the window
# meshes them answer as without meshes for points 1 um inside and outside
# the top rim. One ctest per part.
target_sources(test_core_bridge PRIVATE tests/test_analysis_display_meshes.cpp)
target_link_libraries(test_core_bridge PRIVATE mitcad_geometry_io)
foreach(part IN ITEMS cylinder frustum)
  add_test(NAME core.analysis_display_meshes.${part} COMMAND test_core_bridge analysis_display_meshes ${part})
  set_tests_properties(core.analysis_display_meshes.${part} PROPERTIES TIMEOUT 120)
endforeach()
