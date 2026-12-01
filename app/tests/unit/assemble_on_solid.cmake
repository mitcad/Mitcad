# SPDX-License-Identifier: MIT
# The Assemble group on the Solid tab again and the Assembly tab's wider
# group and Insert group (mitcad#2859): the shipped default layout (its
# resource from command_layout.cmake), the user's layer kept across
# restarts and a settings export and import; plain Qt Core.
target_sources(test_app PRIVATE tests/assemble_on_solid.cpp framework/CommandLayout.cpp
               framework/CommandLayout.hpp framework/SettingsTransfer.cpp framework/SettingsTransfer.hpp)
