# SPDX-License-Identifier: MIT
# The motion each axis of a 3D mouse drives (mitcad#6563): the mapping, the
# settings and the controller. The controller's sources come with
# space_mouse.cmake.
target_sources(test_app PRIVATE tests/space_mouse_action.cpp view/SpaceMouseNavigation.hpp)
