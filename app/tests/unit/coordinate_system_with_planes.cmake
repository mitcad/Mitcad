# SPDX-License-Identifier: MIT
# Coordinate System with the plane tools (mitcad#3955): its place in the
# shipped default layout's Construct groups (the resource from
# command_layout.cmake), a user's changes still applied, and the search's
# plane words through the registry; plain Qt Core.
target_sources(test_app PRIVATE tests/coordinate_system_with_planes.cpp framework/CommandSearchRank.cpp
               framework/CommandSearchRank.hpp framework/CommandRegistry.cpp framework/Command.cpp
               framework/CommandLayout.cpp framework/CommandLayout.hpp)
