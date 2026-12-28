# SPDX-License-Identifier: MIT
# The Start page's Community row (mitcad#2335): nothing sent while MitCad
# Cloud is off, the search's text and category passed to the core's command,
# Copy offered by license and account, Copy to My Projects, the pictures kept:
# plain Qt Core (StartBrowser.cpp is start_browser.cmake's).
# CloudCommunity.cpp also fetches Insert from Community's parts
# (CommunityPart.cpp, mitcad#2360).
target_sources(test_app PRIVATE tests/start_community.cpp cloud/CloudCommunity.cpp cloud/CloudCommunity.hpp
               cloud/CommunityData.cpp cloud/CommunityData.hpp cloud/CommunityPart.cpp cloud/CommunityPart.hpp)
