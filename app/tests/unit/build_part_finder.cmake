# SPDX-License-Identifier: MIT
# Which BUILD part an item of a nested assembly belongs to (mitcad#8052):
# plain Qt Core and the command context's interface.
target_sources(test_app PRIVATE tests/build_part_finder.cpp build/BuildParts.cpp build/BuildModel.hpp
               build/OccurrenceComponents.cpp build/OccurrenceComponents.hpp)
