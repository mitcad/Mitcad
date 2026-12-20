# SPDX-License-Identifier: MIT
# The Property Sets window's dialogs in the window's words (mitcad#5598):
# Add Property's Level and Type lists and the Property Types dialog's
# items and rows; plain Qt Core and the document snapshot's names.
target_sources(test_app PRIVATE tests/property_dialog_texts.cpp browser/PropertyTexts.cpp browser/PropertyTexts.hpp
               browser/DocumentSnapshot.cpp browser/DocumentSnapshot.hpp)
