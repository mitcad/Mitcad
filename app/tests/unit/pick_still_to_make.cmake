# SPDX-License-Identifier: MIT
# A build's message about a selection row with no picks yet is a hint, not
# a failure (mitcad#4890, GitHub mitcad/Mitcad#1648): builtAsks on a
# command state, a list's rows too; a row with picks keeps its error.
target_sources(test_app PRIVATE tests/pick_still_to_make.cpp framework/Command.cpp framework/Command.hpp)
