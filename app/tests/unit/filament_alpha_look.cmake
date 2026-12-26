# SPDX-License-Identifier: MIT
# A translucent filament's opacity in the rendered view (mitcad#6675):
# render::materialOf of an imported filament's appearance. RenderBatch with
# what it links, as final_render_exit.cmake has it.
target_sources(test_app PRIVATE tests/filament_alpha_look.cpp
  framework/Appearances.cpp framework/Appearances.hpp
  render/RenderBatch.cpp render/RenderBatch.hpp
  render/RenderDevice.cpp render/RenderDevice.hpp
  render/RenderMesh.cpp render/RenderMesh.hpp
  render/RenderScene.cpp render/RenderScene.hpp)
target_include_directories(test_app SYSTEM PRIVATE "${MITCAD_CGLTF_INCLUDE_DIR}")
target_link_libraries(test_app PRIVATE TKMesh TKFillet TKPrim TKTopAlgo TKGeomBase TKG3d TKBRep)
