# SPDX-License-Identifier: MIT
# The 2D drafting command line (mitcad#4735): its inputs and how it shows a
# response, against a stand-in of the core's command line.
target_sources(test_app PRIVATE tests/draft_command_line.cpp drawings/DraftCommandLine.cpp drawings/DraftCommandLine.hpp)
