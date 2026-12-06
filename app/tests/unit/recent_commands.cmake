# SPDX-License-Identifier: MIT
# Recent Commands' list (mitcad#3492): its order, its limit, the typed
# matches and the starts that are recorded; plain Qt Core.
target_sources(test_app PRIVATE tests/recent_commands.cpp framework/CommandSearchRank.cpp
               framework/CommandSearchRank.hpp framework/CommandLayout.cpp framework/CommandLayout.hpp)
