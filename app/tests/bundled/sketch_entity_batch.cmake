# SPDX-License-Identifier: MIT
# A shown sketch's entities (mitcad#6489): the styles they share and give up
# when restyled, and which batches draw them.
# The bundle links Qt: on Windows its DLLs are found through PATH.
target_sources(test_app_view PRIVATE tests/sketch_entity_batch.cpp view/SketchEntityBatch.cpp
  view/SketchEntityBatch.hpp view/HiddenEdgeLines.cpp view/HiddenEdgeLines.hpp view/AnchoredDashes.cpp
  view/AnchoredDashes.hpp view/DepthWrite.cpp view/DepthWrite.hpp view/ViewEdges.cpp)
target_link_libraries(test_app_view PRIVATE mitcad_geometry TKService TKV3d TKOpenGl)
add_test(NAME app.sketch_entity_batch COMMAND test_app_view sketch_entity_batch)
set_tests_properties(app.sketch_entity_batch PROPERTIES
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
