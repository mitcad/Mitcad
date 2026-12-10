# SPDX-License-Identifier: MIT
# Perspective with Orthographic Faces during a 3D mouse motion (mitcad#4106):
# the rule and OCCT's camera moved by the motion's rates (TKService).
target_sources(test_app PRIVATE tests/face_projection_space_mouse.cpp view/FaceProjection.hpp
               view/SpaceMouseCamera.hpp view/SpaceMouseNavigation.hpp)
target_link_libraries(test_app PRIVATE TKService)
