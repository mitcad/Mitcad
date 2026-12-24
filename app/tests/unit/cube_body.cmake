# SPDX-License-Identifier: MIT
# A body in the orientation cube's place (mitcad#5825): the 26 directions,
# an asymmetric box and a concave L centred, fitted, undistorted, outwards,
# their regions by direction from the middle, the shapes left unmeshed, a
# body of a turned component in the design's axes (mitcad#5886), and
# nothing for a shape without faces: OCCT's shapes, booleans and meshing.
# Each triangle's face, the colours and the copy kept for every design and
# the next start (mitcad#6379).
target_sources(test_app PRIVATE tests/cube_body.cpp view/CubeBody.cpp view/CubeBody.hpp
  view/CubeBodyKeep.cpp view/CubeBodyKeep.hpp)
target_link_libraries(test_app PRIVATE TKMesh TKPrim TKTopAlgo TKBO)
