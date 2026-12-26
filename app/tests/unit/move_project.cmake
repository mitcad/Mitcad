# SPDX-License-Identifier: MIT
# Move Project to MitCad Cloud… (mitcad#2467, mitcad#2486): a local
# project's designs listed and counted with their folders, its other files
# named as staying, git's and the project's own .mitcad/ folder left out,
# its releases in the plural forms of the build's catalogues (mitcad#6664,
# MITCAD_TEST_TRANSLATIONS_DIR), the words of the Start page's add card in
# its move form (its choices, one project or a project per folder) and of
# the notice after the move: plain Qt Core (cloud/SpaceData.cpp, for its parts, is start_groups.cmake's).
target_sources(test_app PRIVATE tests/move_project.cpp cloud/MoveProject.cpp cloud/MoveProject.hpp)
