# SPDX-License-Identifier: MIT
# The points spread over a face's triangles where the view's pick places
# try a whole body when no middle of its faces picks it (mitcad#3507):
# OCCT's shapes and meshing.
target_sources(test_app PRIVATE tests/pick_spread.cpp view/PickSpread.hpp)
target_link_libraries(test_app PRIVATE TKMesh TKPrim TKTopAlgo)
