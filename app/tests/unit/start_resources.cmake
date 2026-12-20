# SPDX-License-Identifier: MIT
# The Start page's Resources carry their commands' names and icons
# (mitcad#5576): plain Qt Core.
target_sources(test_app PRIVATE tests/start_resources.cpp files/StartResources.cpp files/StartResources.hpp)
