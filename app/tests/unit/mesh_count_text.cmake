# SPDX-License-Identifier: MIT
# How many elements a mesh has or will have, in words (mitcad#6951,
# simulate/MeshCountText.hpp): plain Qt Core (simulate/MeshingText.cpp comes
# with meshing_text.cmake).
target_sources(test_app PRIVATE tests/mesh_count_text.cpp simulate/MeshCountText.cpp simulate/MeshCountText.hpp)
