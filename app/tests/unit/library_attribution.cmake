# SPDX-License-Identifier: MIT
# Insert from Library's attribution names the library's homepage, or the
# address it was got from, never a folder of this computer (mitcad#5612):
# plain Qt Core.
target_sources(test_app PRIVATE tests/library_attribution.cpp files/LibraryAttribution.cpp files/LibraryAttribution.hpp)
