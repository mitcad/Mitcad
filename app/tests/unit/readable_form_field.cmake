# SPDX-License-Identifier: MIT
# A command panel's form value fields (mitcad#2688): an ordinary value with
# its unit whole beside the field's buttons, the field under its label where
# beside it the value would be cut. Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/readable_form_field.cpp framework/ListLineLayout.cpp
               framework/ListLineLayout.hpp)
