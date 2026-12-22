# SPDX-License-Identifier: MIT
# The file names a drawing's and a cut sheet's Export… and Print and a
# sketch's Print suggest (mitcad#5484): the design's file name, with the
# item's name when the design has more than one of its kind (drawings and
# cut sheets counted together), the design's name once for an item named as
# it; a Flat Pattern's DXF and a die line: "<design> - <body>" (mitcad#5790).
# files/Print3d.cpp is in test_app already (app/CMakeLists.txt).
target_sources(test_app PRIVATE tests/design_item_file_base.cpp)
