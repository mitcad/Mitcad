# SPDX-License-Identifier: MIT
# The file names a drawing's Export… and Print, a Flat Pattern's Export
# DXF… and a sketch's Print suggest (mitcad#5484): the design's file name,
# with the item's name when the design has more than one of its kind.
# files/Print3d.cpp is in test_app already (app/CMakeLists.txt).
target_sources(test_app PRIVATE tests/design_item_file_base.cpp)
