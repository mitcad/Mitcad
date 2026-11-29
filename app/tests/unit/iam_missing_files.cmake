# SPDX-License-Identifier: MIT
# The missing files of an .iam import (mitcad#2658): the listing's missing
# rows, the remembered search folders, a folder searched by name; plain
# Qt Core.
target_sources(test_app PRIVATE tests/iam_missing_files.cpp files/IamMissingFiles.cpp files/IamMissingFiles.hpp)
