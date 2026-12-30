# SPDX-License-Identifier: MIT
# Linked designs whose files are not there (mitcad#7826): where a searched
# folder has them, and the folder a file dialog starts in. The search by name
# is the one of an .iam import's missing files.
target_sources(test_app PRIVATE tests/missing_links.cpp files/MissingLinks.cpp files/MissingLinks.hpp
               files/IamMissingFiles.cpp files/IamMissingFiles.hpp)
