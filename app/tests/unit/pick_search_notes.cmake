# SPDX-License-Identifier: MIT
# The pick place searches noted on a UI test driver's step (mitcad#5766,
# framework/PickSearchNotes.hpp): the count, the sum and the costliest
# search's words, the record started again by each take; plain Qt Core.
target_sources(test_app PRIVATE tests/pick_search_notes.cpp framework/PickSearchNotes.cpp
                                framework/PickSearchNotes.hpp)
