# SPDX-License-Identifier: MIT
# The axes' letters in the 3D view, text or pictures (mitcad#7300, GitHub
# mitcad/Mitcad#2024): the orientation cube and the CAM work zeros' arrows in
# OCCT's interactive context, with no window, view or OpenGL context.
target_sources(test_app PRIVATE tests/axis_letters.cpp view/AxisLetters.cpp view/AxisLetters.hpp
  view/ViewportSamples.hpp view/ViewCube.cpp view/ViewCube.hpp view/ViewCubeLabel.cpp view/ViewCubeLabel.hpp
  view/CubeBody.cpp view/CubeBody.hpp)
target_link_libraries(test_app PRIVATE TKG3d TKService TKV3d TKOpenGl TKMesh TKPrim TKTopAlgo TKBO)
