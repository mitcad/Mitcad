# SPDX-License-Identifier: MIT
# A construction curve's connected runs for its dashes behind faces
# (mitcad#8053).
# The bundle links Qt: on Windows its DLLs are found through PATH.
target_sources(test_app_view PRIVATE tests/curve_runs.cpp view/HiddenEdgeLines.cpp view/HiddenEdgeLines.hpp
  view/AnchoredDashes.cpp view/AnchoredDashes.hpp view/DepthWrite.cpp view/DepthWrite.hpp view/ViewEdges.cpp)
target_link_libraries(test_app_view PRIVATE mitcad_geometry TKService TKV3d TKOpenGl)
add_test(NAME app.curve_runs COMMAND test_app_view curve_runs)
set_tests_properties(app.curve_runs PROPERTIES
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
