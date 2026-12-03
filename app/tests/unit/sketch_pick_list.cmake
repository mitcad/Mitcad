# SPDX-License-Identifier: MIT
# Which curves the pick list of sketch editing lists (mitcad#2957): the
# sketch model's data and plane geometry.
target_sources(test_app PRIVATE tests/sketch_pick_list.cpp sketch/SketchPickList.cpp sketch/SketchPickList.hpp
                                sketch/SketchGeometry.cpp)
