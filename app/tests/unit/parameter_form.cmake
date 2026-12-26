# SPDX-License-Identifier: MIT
# The form panel (mitcad#2691, docs/parameter-forms.md): a shelf bracket's
# form read from a synthetic `form` query, its controls, the reset button,
# a hidden field and the `configure` commands its edits send, and the page
# it scrolls in (mitcad#6527). Qt Widgets on the offscreen platform; the
# icons, the theme and framework/Numbers.cpp are in test_app already.
target_sources(test_app PRIVATE tests/parameter_form.cpp forms/FormData.cpp forms/FormData.hpp
               forms/FormPage.cpp forms/FormPage.hpp forms/ParameterForm.cpp forms/ParameterForm.hpp browser/ConfigurationsData.cpp
               browser/ConfigurationsData.hpp)
