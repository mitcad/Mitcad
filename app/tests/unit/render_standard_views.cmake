# SPDX-License-Identifier: MIT
# The standard views fitted to the bodies (mitcad#5432): render::fittedCamera
# and render::standardViewAxes, shared by mitcad-cli render --view and the
# Render workspace's Render All Shots, render::frameGroup (mitcad#7852) and
# render::originOf (mitcad#7853). RenderBatch with what it links, as
# final_render_exit.cmake has it.
target_sources(test_app PRIVATE tests/render_standard_views.cpp
  framework/Appearances.cpp framework/Appearances.hpp
  render/RenderBatch.cpp render/RenderBatch.hpp
  render/RenderDevice.cpp render/RenderDevice.hpp
  render/RenderMesh.cpp render/RenderMesh.hpp
  render/RenderScene.cpp render/RenderScene.hpp)
target_include_directories(test_app SYSTEM PRIVATE "${MITCAD_CGLTF_INCLUDE_DIR}")
target_link_libraries(test_app PRIVATE TKMesh TKFillet TKPrim TKTopAlgo TKGeomBase TKG3d TKBRep TKMath TKService)
