# SPDX-License-Identifier: MIT
# Every label under a toolbar icon whole in every language where it is
# whole in English (mitcad#4800, mitcad#4842): the short labels and the
# default layout's buttons. Reads the build's compiled catalogues
# (MITCAD_TEST_TRANSLATIONS_DIR) and the default layout (:/layout/default.json,
# the resource of command_layout.cmake); the labels are looked up as the
# toolbar looks them up.
target_sources(test_app PRIVATE tests/ribbon_label_fit.cpp framework/RibbonLabels.cpp framework/RibbonLabels.hpp
               framework/CommandLayout.cpp framework/CommandLayout.hpp)
