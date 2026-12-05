# SPDX-License-Identifier: MIT
# A shell that the geometry kernel's offset fails with a text of its own, and
# whose cavity cannot be built either, is refused in words, and a cavity that
# hollows nothing in a body far thicker than the wall does not say that the
# wall fits nowhere (mitcad#2968).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_kernel_text_in_words.cpp)
add_test(NAME geometry.shell_kernel_text_in_words COMMAND test_geometry_loft_shell shell_kernel_text_in_words)
set_tests_properties(geometry.shell_kernel_text_in_words PROPERTIES TIMEOUT 300)
