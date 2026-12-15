# SPDX-License-Identifier: MIT
# Preferences › Display › Light sources (mitcad#4698): the lights' angles and
# colors, the balanced defaults against the washout reported, each control's
# effect, saving, bounding, older settings and the windows' notifier, and the
# Preview's drawing. Qt Core, Gui and Widgets (the Preview; framework/Theme.cpp
# for the body and edge colors is in test_app already).
target_sources(test_app PRIVATE tests/view_lighting.cpp view/ViewLighting.cpp view/ViewLighting.hpp
               view/LightingPreview.cpp view/LightingPreview.hpp)
