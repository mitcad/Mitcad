# SPDX-License-Identifier: MIT
# A MitCad Cloud project's picture (mitcad#2357): written once per changed
# picture, never for a local or git project, its PNG within its size.
target_sources(test_app PRIVATE tests/cloud_preview.cpp cloud/CloudPreview.cpp cloud/CloudPreview.hpp)
