# SPDX-License-Identifier: MIT
# A Community card's tag pills (mitcad#2484): as many as the card's room
# holds, in lines within its height, the rest behind a "+N" pill; plain C++.
target_sources(test_app PRIVATE tests/community_tag_layout.cpp files/CommunityTagLayout.cpp
               files/CommunityTagLayout.hpp)
