# SPDX-License-Identifier: MIT
# The runs, the surface, the shades, the snapshots' places, the log lines
# and the material left in words (cam_section.cpp): plain Qt Core.
target_sources(test_app PRIVATE tests/cam_stock.cpp cam/CamStock.cpp cam/CamStock.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
