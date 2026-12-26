# SPDX-License-Identifier: MIT
# The size Insert from Library opens at on small, large and scaled screens,
# a size kept from before, and its details column (mitcad#6923): plain Qt
# Core.
target_sources(test_app PRIVATE tests/library_window_size.cpp files/LibraryWindowSize.cpp files/LibraryWindowSize.hpp)
