# SPDX-License-Identifier: MIT
# Simulate's section view (I8): the cut of the stock along X, Y and Z, its
# face's kinds and lines, and what it reads at a point. Plain Qt Core, with
# cam_stock.cmake's cam/CamStock.cpp and cam_toolpaths.cmake's
# cam/CamToolpaths.cpp.
target_sources(test_app PRIVATE tests/cam_section.cpp cam/CamSection.cpp cam/CamSection.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
