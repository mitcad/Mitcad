# SPDX-License-Identifier: MIT
# The Version History window's comparison in the interface language, part
# by part (mitcad#3148): in English unchanged, the model's parts apart from
# the application's words, and in German with the build's catalogue.
target_sources(test_app PRIVATE tests/version_comparison.cpp files/VersionComparison.cpp files/VersionComparison.hpp)
