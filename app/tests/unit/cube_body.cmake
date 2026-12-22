# SPDX-License-Identifier: MIT
# A body in the orientation cube's place (mitcad#5825): the 26 directions,
# an asymmetric box and a concave L centred, fitted, undistorted, outwards,
# their regions by direction from the middle, the shapes left unmeshed, and
# nothing for a shape without faces: OCCT's shapes, booleans and meshing.
target_sources(test_app PRIVATE tests/cube_body.cpp view/CubeBody.cpp view/CubeBody.hpp)
target_link_libraries(test_app PRIVATE TKMesh TKPrim TKTopAlgo TKBO)
