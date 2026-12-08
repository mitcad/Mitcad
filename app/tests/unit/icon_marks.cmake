# SPDX-License-Identifier: MIT
# A mark over a shape hides it on the dark theme too: the shape under the
# information mark, Design Policy's shield and Property Sets' front card
# ends at the mark's outline (mitcad#3474).
target_sources(test_app PRIVATE tests/icon_marks.cpp)
