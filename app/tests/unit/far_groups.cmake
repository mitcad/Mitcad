# SPDX-License-Identifier: MIT
# A design shown in groups far apart (mitcad#7093): how large a camera draws
# a group and which one its depth range follows.
target_sources(test_app PRIVATE tests/far_groups.cpp view/FarGroups.hpp)
target_link_libraries(test_app PRIVATE TKService)
