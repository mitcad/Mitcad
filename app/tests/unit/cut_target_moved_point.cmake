# SPDX-License-Identifier: MIT
# A failed Affected components row of a moved occurrence (mitcad#5965): its
# point painted where the occurrence puts it. The panel's sources come with
# cut_targets.cmake, framework/NoticePlaces.cpp with notice_places.cmake;
# the places' shapes are OCCT's vertices, edges and boxes.
target_sources(test_app PRIVATE tests/cut_target_moved_point.cpp framework/NoticePlaceShapes.cpp
               framework/NoticePlaceShapes.hpp)
target_link_libraries(test_app PRIVATE TKPrim TKTopAlgo TKBRep TKG3d TKMath)
