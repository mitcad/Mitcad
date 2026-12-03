# SPDX-License-Identifier: MIT
# Suggest with AI in MitCad Cloud's publish forms (mitcad#2609): the chat
# message and its context, and what cloud_publish_suggest fills (the extra
# categories' line, the tags, the category's check), plain Qt Core
# (cloud/SpaceData.cpp is start_groups.cmake's).
target_sources(test_app PRIVATE tests/publish_suggest.cpp cloud/PublishSuggest.cpp cloud/PublishSuggest.hpp)
