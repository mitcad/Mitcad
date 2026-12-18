# SPDX-License-Identifier: MIT
# test_app's run in parts and its times (mitcad#5182): the options, each
# entry point's part by its name, the CPU time; tests/UnitTestRun.cpp is in
# test_app already (app/CMakeLists.txt). Plain Qt Core.
target_sources(test_app PRIVATE tests/unit_test_parts.cpp)
