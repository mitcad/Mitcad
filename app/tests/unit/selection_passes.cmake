# SPDX-License-Identifier: MIT
# The passes that show the selection while a queued pick replaces it
# (mitcad#7748): plain Qt Core.
target_sources(test_app PRIVATE tests/selection_passes.cpp framework/SelectionPasses.hpp)
