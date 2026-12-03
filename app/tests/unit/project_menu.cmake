# SPDX-License-Identifier: MIT
# File › Project (mitcad#2628): the submenu's title per project kind and
# Sync's choice per kind; plain Qt Core.
target_sources(test_app PRIVATE tests/project_menu.cpp files/ProjectMenu.cpp files/ProjectMenu.hpp
               files/ProjectStorage.cpp files/ProjectStorage.hpp)
