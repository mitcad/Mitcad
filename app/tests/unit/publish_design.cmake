# SPDX-License-Identifier: MIT
# Publish Design to MitCad Cloud… (mitcad#2470, mitcad#2480, mitcad#2487):
# the add card's command, and an untitled design's words and staged file name,
# plain Qt Core (cloud/MoveProject.cpp, which move_project.cmake adds to the
# target, and cloud/SpaceData.cpp, start_groups.cmake's).
target_sources(test_app PRIVATE tests/publish_design.cpp)
