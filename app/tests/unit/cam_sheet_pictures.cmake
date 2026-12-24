# SPDX-License-Identifier: MIT
# The setup sheet's pictures (setup sheets SS4): where each looks from, and
# the pictures put into the sheet's places or the places taken out. Plain
# Qt Core, with cam_toolpaths.cmake's cam/CamToolpaths.cpp.
target_sources(test_app PRIVATE tests/cam_sheet_pictures.cpp cam/CamSheetPictures.cpp cam/CamSheetPictures.hpp)
