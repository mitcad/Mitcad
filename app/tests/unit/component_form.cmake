# SPDX-License-Identifier: MIT
# The forms of configurable designs where they are inserted (mitcad#2691,
# docs/parameter-forms.md places 2 and 3): the form panel's fx affordance,
# Edit Options' `form` query and the commands of its edits, its scope and
# its per-occurrence options, and Insert from Library's query and
# `parameters`, on a synthetic cable box's form. The form panel
# (parameter_form.cmake) and library/PartOptions.cpp (part_options.cmake)
# are in test_app already.
target_sources(test_app PRIVATE tests/component_form.cpp library/ComponentForm.cpp library/ComponentForm.hpp)
