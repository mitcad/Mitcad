# SPDX-License-Identifier: MIT
# A 3D mouse's physical buttons on Preferences' 3D Mouse tab (mitcad#2678):
# rows added from a press and by choice, a SpaceMouse Enterprise's profile
# through a save and a reload, padding and a None chosen by the user. The
# controller's sources come with space_mouse.cmake, the page's with the
# application's.
target_sources(test_app PRIVATE tests/space_mouse_buttons.cpp)
