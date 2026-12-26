# SPDX-License-Identifier: MIT
# What the CNC panels and windows say with a length in it, in millimetres and
# in inches (mitcad#6458). Plain Qt Core, with cam_toolpaths.cmake's
# cam/CamToolpaths.cpp and cam_length_texts.cmake's cam/CamMessages.cpp.
target_sources(test_app PRIVATE tests/cam_unit_texts.cpp cam/CamUnitTexts.cpp cam/CamUnitTexts.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
