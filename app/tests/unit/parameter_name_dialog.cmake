# SPDX-License-Identifier: MIT
# Make Parameter…'s name dialog (mitcad#6560): the reason under the field
# and OK while a name is typed; Qt Widgets on the offscreen platform. The
# name check (ParameterSuggest) and the theme are in test_app already
# (parameter_suggest.cmake).
target_sources(test_app PRIVATE tests/parameter_name_dialog.cpp
               framework/ParameterNameDialog.cpp framework/ParameterNameDialog.hpp)
