# SPDX-License-Identifier: MIT
# A page of the Notebook in its editor (mitcad#8137, notebook/PageText): Qt
# Widgets on the offscreen platform. Its list of links is link_offer.cmake's,
# framework/TestSync.cpp browser_roles.cmake's, framework/Theme.cpp test_app's.
target_sources(test_app PRIVATE tests/page_text.cpp notebook/PageText.cpp notebook/PageText.hpp)
