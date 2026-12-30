# SPDX-License-Identifier: MIT
# The Property Sets window's title (mitcad#7662); plain Qt Core. The root's
# shown name (browser/DocumentSnapshot.cpp, document_snapshot.cmake) is in
# test_app already.
target_sources(test_app PRIVATE tests/property_sets_title.cpp browser/PropertyTexts.cpp browser/PropertyTexts.hpp)
