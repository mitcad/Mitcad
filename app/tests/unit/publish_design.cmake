# SPDX-License-Identifier: MIT
# Publish Design to MitCad Cloud… (mitcad#2470, mitcad#2480, mitcad#2487):
# the add card's words, its command and the notices after it (in the
# gallery, or a draft whose publication was refused), plain Qt Core
# (cloud/MoveProject.cpp, which move_project.cmake adds to the target, and
# cloud/SpaceData.cpp, start_groups.cmake's).
target_sources(test_app PRIVATE tests/publish_design.cpp)
