# SPDX-License-Identifier: MIT
# When the command walk closes what a walked command opened (mitcad#7042);
# header only.
target_sources(test_app PRIVATE tests/walk_settle.cpp framework/WalkSettle.hpp)
