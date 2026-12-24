# SPDX-License-Identifier: MIT
# Move/Copy in a 3D sketch without the view (mitcad#6144): its point picks
# and the log line of the moved points.
target_sources(test_app PRIVATE tests/sketch3d_move.cpp sketch/Sketch3dMove.cpp sketch/Sketch3dMove.hpp
                                sketch/Sketch3dModel.cpp sketch/Sketch3dModel.hpp)
