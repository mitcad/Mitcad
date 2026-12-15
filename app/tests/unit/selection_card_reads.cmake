# SPDX-License-Identifier: MIT
# The selection card's model reads (mitcad#4944): what a pick asks for the
# lines the card shows, and the reads off the UI thread with a slow model;
# plain Qt Core.
target_sources(test_app PRIVATE tests/selection_card_reads.cpp framework/SelectionCardReads.cpp
               framework/SelectionCardReads.hpp)
