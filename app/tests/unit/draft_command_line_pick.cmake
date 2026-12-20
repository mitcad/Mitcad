# SPDX-License-Identifier: MIT
# The 2D drafting command line's entity pick (mitcad#4742): what it sends
# for an entity picked in the drawing area. DraftCommandLine.cpp comes with
# draft_command_line.cmake.
target_sources(test_app PRIVATE tests/draft_command_line_pick.cpp)
