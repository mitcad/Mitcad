# SPDX-License-Identifier: MIT
# MitCad links (mitcad#2403): a start's argument as a link, the forwarding
# socket's name and bytes, the policy, Preferences › Links' defaults and
# the words a person reads.
target_sources(test_app PRIVATE tests/cloud_links.cpp cloud/CloudLinkData.cpp cloud/CloudLinkData.hpp)
