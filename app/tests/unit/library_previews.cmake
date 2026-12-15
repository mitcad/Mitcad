# SPDX-License-Identifier: MIT
# A Community component's kept picture asked again on Update (mitcad#4684):
# its ETag or Last-Modified sent, a 304 keeps it, a new picture replaces it,
# a failure keeps the old one; against a small HTTP server of the test's own.
target_sources(test_app PRIVATE tests/library_previews.cpp cloud/LibraryPreviews.cpp cloud/LibraryPreviews.hpp)
target_link_libraries(test_app PRIVATE Qt6::Network)
