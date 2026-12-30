# SPDX-License-Identifier: MIT
# The shell's words where Tangent Chain carries the removed face over every
# face of a cylinder with rounded rims, or over most of them (a refusal that
# says so), and the amounts of its warning that the wall is thinner than
# given, never "(0.00 mm less)" (mitcad#3070); and where the chain leaves
# scraps, many groups of faces or a face met almost smoothly, the cavity is
# not tried (mitcad#7190).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_tangent_chain_words.cpp)
add_test(NAME geometry.shell_tangent_chain_words COMMAND test_geometry_loft_shell shell_tangent_chain_words)
set_tests_properties(geometry.shell_tangent_chain_words PROPERTIES TIMEOUT 300)
