# SPDX-License-Identifier: MIT
# What a drawing view is named in the sheet's lines, the annotation dialogs
# and the list of several selected items (mitcad#6224): plain Qt Core, the
# header drawings/ViewName.hpp alone.
target_sources(test_app PRIVATE tests/drawing_view_name.cpp drawings/ViewName.hpp)
