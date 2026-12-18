# SPDX-License-Identifier: MIT
# The Mesh tab (mitcad#5250): the shipped default layout's Mesh tab and the
# Solid tab's Mesh menu (the layout resource from command_layout.cmake), the
# buttons' labels, and a user layer of an earlier version upgraded once;
# plain Qt Core.
target_sources(test_app PRIVATE tests/mesh_tab.cpp framework/CommandLayout.cpp framework/CommandLayout.hpp
               framework/RibbonLabels.cpp framework/RibbonLabels.hpp)
