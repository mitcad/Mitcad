# SPDX-License-Identifier: MIT
# The Property Sets window's cells in the interface's words (mitcad#5575):
# units with ² and ³, the Type and Source labels and the root named as the
# Browser names it; plain Qt Core and the document snapshot's names.
target_sources(test_app PRIVATE tests/property_set_texts.cpp browser/PropertyTexts.cpp browser/PropertyTexts.hpp
               browser/DocumentSnapshot.cpp browser/DocumentSnapshot.hpp)
