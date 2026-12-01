# SPDX-License-Identifier: MIT
# A value field's step buttons follow the press itself (mitcad#2873): rapid
# clicks, a release held back by a wait, a hold after a wait and a dialog
# taking the mouse, on the offscreen platform. ParameterField's sources are
# listed by tests/unit/parameter_suggest.cmake.
target_sources(test_app PRIVATE tests/step_button_hold.cpp)
