# SPDX-License-Identifier: MIT
# The update notice's text and buttons for a release with or without a
# download for this platform (mitcad#1390), and which platform's asset a
# build installs (mitcad#2994): plain Qt Core.
target_sources(test_app PRIVATE tests/update_offer.cpp update/UpdateOffer.cpp update/UpdateOffer.hpp
               update/UpdatePlatform.hpp)
