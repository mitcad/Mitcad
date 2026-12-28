# SPDX-License-Identifier: MIT
# The edges added between the ones picked round a CAM Boundary, and the note
# about them.
target_sources(test_app PRIVATE tests/cam_edge_fill.cpp cam/CamEdgeFill.cpp cam/CamEdgeFill.hpp
               framework/Command.cpp framework/Command.hpp)
