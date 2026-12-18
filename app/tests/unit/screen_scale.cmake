# SPDX-License-Identifier: MIT
# View › Zoom to Scale… (mitcad#5164): the screen densities, the calibrations
# kept per screen, the scale typed and the view height at it, and the
# settings transfer's group of the calibrations; plain Qt Core
# (framework/Numbers.cpp is in test_app already).
target_sources(test_app PRIVATE tests/screen_scale.cpp view/ScreenScale.cpp view/ScreenScale.hpp
               drawings/DrawingTools.cpp drawings/DrawingTools.hpp framework/SettingsTransfer.cpp
               framework/SettingsTransfer.hpp)
