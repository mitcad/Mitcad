# SPDX-License-Identifier: MIT
# Numbered image files (mitcad#5432): Quick Snapshot's and the Render
# workspace's Save… names, and Quick Snapshot's format: plain Qt Core.
target_sources(test_app PRIVATE tests/numbered_file_name.cpp framework/NumberedFileName.cpp
               framework/NumberedFileName.hpp view/QuickSnapshot.cpp view/QuickSnapshot.hpp)
