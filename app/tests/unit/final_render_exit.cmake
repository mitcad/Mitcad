# SPDX-License-Identifier: MIT
# The final render's worker ends after its image (mitcad#4556):
# render::FinalRender's finished() at the worker's "done", exited() once the
# process is gone, the next job in the same file after it, an exit status
# other than 0 and a cancel while the worker is ending. The worker is a
# stand-in that stays after "done" (tests/final_render_stub_worker.cpp,
# Qt Core only: app.unit's PATH has Qt's DLLs, which it inherits).
add_executable(test_final_render_stub tests/final_render_stub_worker.cpp)
target_include_directories(test_final_render_stub PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_libraries(test_final_render_stub PRIVATE Qt6::Core mitcad_warnings)
target_sources(test_app PRIVATE tests/final_render_exit.cpp
  framework/Appearances.cpp framework/Appearances.hpp
  render/RenderBatch.cpp render/RenderBatch.hpp
  render/RenderDevice.cpp render/RenderDevice.hpp
  render/RenderMesh.cpp render/RenderMesh.hpp
  render/RenderScene.cpp render/RenderScene.hpp)
target_include_directories(test_app SYSTEM PRIVATE "${MITCAD_CGLTF_INCLUDE_DIR}")
target_link_libraries(test_app PRIVATE TKMesh TKFillet TKPrim TKTopAlgo TKGeomBase TKG3d TKBRep)
add_dependencies(test_app test_final_render_stub)
target_compile_definitions(test_app PRIVATE
  "MITCAD_TEST_FINAL_RENDER_STUB=\"$<TARGET_FILE:test_final_render_stub>\"")
