# SPDX-License-Identifier: MIT
# The shared pick list's painted row texts (mitcad#5797, GitHub
# mitcad/Mitcad#1822): the widget itself (view/PickList), its colours from
# framework/Theme.cpp (in test_app already).
target_sources(test_app PRIVATE tests/pick_list_text.cpp view/PickList.cpp view/PickList.hpp)
