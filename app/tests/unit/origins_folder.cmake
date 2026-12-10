# SPDX-License-Identifier: MIT
# A component's origins hidden for it alone (mitcad#3997): the document
# snapshot reads the display's `origins` folder, and its joint origins are
# then a hidden kind, neither drawn nor picked.
target_sources(test_app PRIVATE tests/origins_folder.cpp browser/DocumentSnapshot.cpp browser/DocumentSnapshot.hpp)
