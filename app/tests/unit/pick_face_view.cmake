# SPDX-License-Identifier: MIT
# The view a component is shown in while its mount face is picked
# (mitcad#7326): the choice of the face, the direction and the size, on
# OCCT's shapes and cameras.
target_sources(test_app PRIVATE tests/pick_face_view.cpp view/PickFaceView.cpp view/PickFaceView.hpp)
target_link_libraries(test_app PRIVATE mitcad_geometry TKService TKMesh TKPrim TKTopAlgo TKBO TKGeomBase)
