# SPDX-License-Identifier: MIT
# How the configuration's rows are offered (mitcad#2691, docs/ui-conventions.md
# Configurations): an open table's Preset chooser, a closed table's row
# shown where its options choose it and its Row chooser where they do not,
# the Options tab's rows' values, Edit Options following a closed table's
# row, on a synthetic drawer front. The form panel and browser/
# ConfigurationsData.cpp (parameter_form.cmake) and library/ComponentForm.cpp
# (component_form.cmake) are in test_app already.
target_sources(test_app PRIVATE tests/configuration_rows.cpp)
