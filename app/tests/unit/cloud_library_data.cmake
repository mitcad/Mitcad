# SPDX-License-Identifier: MIT
# The Community library as plain data (mitcad#2776): the commands of the
# Library Manager, the group picker and Insert from Library, the tree, the
# catalog, the review states, the changes and the curated placement read
# from the core's answers, the review in words: plain Qt Core.
target_sources(test_app PRIVATE tests/cloud_library_data.cpp cloud/CloudLibraryData.cpp cloud/CloudLibraryData.hpp)
