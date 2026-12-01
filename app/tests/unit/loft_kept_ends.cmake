# SPDX-License-Identifier: MIT
# An edited loft's ends keep what the Loft and Surface Loft panels do not
# show (mitcad#2885): a Direction end's `"fit": "quarters"` stays while the
# end keeps its condition, on a command state.
target_sources(test_app PRIVATE tests/loft_kept_ends.cpp commands/LoftEnds.cpp commands/LoftEnds.hpp
               framework/Command.cpp framework/Command.hpp)
