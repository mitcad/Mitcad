# SPDX-License-Identifier: MIT
# The Chat panel's conversation following its end as replies arrive, the
# reader's place held when scrolled back (mitcad#2961): plain Qt Widgets.
target_sources(test_app PRIVATE tests/end_follower.cpp framework/EndFollower.cpp framework/EndFollower.hpp)
