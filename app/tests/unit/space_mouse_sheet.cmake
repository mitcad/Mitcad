# SPDX-License-Identifier: MIT
# A 3D mouse on a drawing's sheet (mitcad#3132): the sheet's pan and zoom
# step, the buttons' commands in a drawing, the controller's planar target
# and the sheet's own motion on the offscreen platform. The controller's
# sources come with space_mouse.cmake, the sheet's with
# drawing_sheet_view.cmake.
target_sources(test_app PRIVATE tests/space_mouse_sheet.cpp view/SpaceMouseSheet.hpp)
