# SPDX-License-Identifier: MIT
# Outside programs started with the user's environment (mitcad#4099): the
# user's QT_SCALE_FACTOR back, MitCad's own variables out, the log line and a
# started shell's environment: plain Qt Core. InterfaceSize.cpp comes with
# interface_size.cmake.
target_sources(test_app PRIVATE tests/outside_program.cpp framework/OutsideProgram.cpp framework/OutsideProgram.hpp)
