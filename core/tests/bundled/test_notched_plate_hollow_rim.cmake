# SPDX-License-Identifier: MIT
# The stress corpus' notched spline plate (the notch 1e-4 clear of the
# outline's closing point) hollowed 0.2 with its top removed and its rim
# rounded 0.1 on both loops, step by step through the model and the real
# kernel (mitcad#4209); where a step fails, the kernel's own construction
# of geometry.port.4171 is run on the model's body and its outcome printed.
target_sources(test_core_bridge PRIVATE tests/test_notched_plate_hollow_rim.cpp)
add_test(NAME core.notched_plate_hollow_rim COMMAND test_core_bridge notched_plate_hollow_rim)
set_tests_properties(core.notched_plate_hollow_rim PROPERTIES TIMEOUT 600)
