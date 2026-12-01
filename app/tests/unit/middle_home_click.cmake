# SPDX-License-Identifier: MIT
# The middle-button double-click's home view (mitcad#2663): still clicks,
# drags, keys, other buttons, a lost release: plain Qt Core.
target_sources(test_app PRIVATE tests/middle_home_click.cpp view/MiddleHomeClick.hpp)
