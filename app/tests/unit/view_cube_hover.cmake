# SPDX-License-Identifier: MIT
# The orientation cube's hover while the camera turns (mitcad#6567, GitHub
# mitcad/Mitcad#1909): the cube itself (view/ViewCube.cpp) in OCCT's
# interactive context, with no window, view or OpenGL context.
# framework/Theme.cpp is in test_app already.
target_sources(test_app PRIVATE tests/view_cube_hover.cpp view/ViewCube.cpp view/ViewCube.hpp
  view/AxisLetters.cpp view/AxisLetters.hpp view/ViewportSamples.hpp
  view/ViewCubeLabel.cpp view/ViewCubeLabel.hpp view/CubeBody.cpp view/CubeBody.hpp)
target_link_libraries(test_app PRIVATE TKService TKV3d TKOpenGl TKMesh TKPrim TKTopAlgo TKBO)
