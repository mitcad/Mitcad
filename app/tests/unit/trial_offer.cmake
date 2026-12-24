# SPDX-License-Identifier: MIT
# What a trial version's update check says and offers (mitcad#5973), its
# buttons in a window's bar, the trial's own names and its installation for
# all users: Qt Widgets on the offscreen platform (UpdateRow.cpp and
# UpdateNotice.cpp are in test_app already, update_row.cmake).
target_sources(test_app PRIVATE tests/trial_offer.cpp update/TrialOffer.cpp update/TrialOffer.hpp
               framework/TrialIdentity.hpp)
