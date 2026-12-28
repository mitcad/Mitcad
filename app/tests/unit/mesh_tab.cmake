# SPDX-License-Identifier: MIT
# The Mesh tab (mitcad#5250): a user layer of an earlier version upgraded
# once, with the shipped default layout (the layout resource from
# command_layout.cmake); plain Qt Core.
target_sources(test_app PRIVATE tests/mesh_tab.cpp framework/CommandLayout.cpp framework/CommandLayout.hpp
               framework/RibbonLabels.cpp framework/RibbonLabels.hpp)
