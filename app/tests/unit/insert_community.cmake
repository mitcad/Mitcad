# SPDX-License-Identifier: MIT
# Insert from Community (mitcad#2360): Show drafts passed to the search,
# drafts read from the cards and the publication, the part's command and
# its answer read, nothing sent while MitCad Cloud is off, the design
# chosen, the component's Community properties with the attribution only
# where the license asks for it, the undo step's label and the logs' line
# of the cards; a draft's card asking for its project's picture, asked for
# again after a failure, and what a publication holds (its designs by
# readable names, a component library, the card's note; mitcad#3997):
# plain Qt Core (CloudCommunity.cpp, CommunityData.cpp and
# CommunityPart.cpp are start_community.cmake's).
target_sources(test_app PRIVATE tests/insert_community.cpp)
