# SPDX-License-Identifier: MIT
# The tutorial sources and MitCad Cloud courses the user trusts (mitcad#2679):
# the public repository, an added source, an older source not confirmed, a
# confirmed course and its link's question, removal, and the outward
# commands kept to the public repository; plain Qt Core (TutorialSources.cpp
# comes with tutorial_sources.cmake, TutorialPageRules.cpp with
# tutorial_page_rules.cmake, CloudLinkData.cpp with cloud_links.cmake).
target_sources(test_app PRIVATE tests/tutorial_trust.cpp)
