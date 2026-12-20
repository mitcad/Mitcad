# SPDX-License-Identifier: MIT
# A sketch entity's pick place and an edge without a curve (mitcad#5659,
# GitHub mitcad/Mitcad#1782): OCCT's shape building only.
target_sources(test_app PRIVATE tests/sketch_entity_pick.cpp sketch/SketchEntityPick.cpp sketch/SketchEntityPick.hpp)
target_link_libraries(test_app PRIVATE TKTopAlgo TKBRep TKG3d TKG2d TKMath)
