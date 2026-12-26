# SPDX-License-Identifier: MIT
# How far a study's meshing is, in the status line's words (mitcad#6747,
# simulate/MeshingText.hpp): plain Qt Core.
target_sources(test_app PRIVATE tests/meshing_text.cpp simulate/MeshingText.cpp simulate/MeshingText.hpp)
