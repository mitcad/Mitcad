# SPDX-License-Identifier: MIT
# How Windows answers a commit beyond its commit limit while a page file can
# still grow (mitcad#7536): waited for, failed, or given when asked again.
# Each step is in the test's log, and the figures of each pass also in the
# run's output (its `finding: ` lines); they are what the memory guard's
# commit_room (core/cpp/bridge/memory.cpp) and MEMORY_FAST rest on. It fills
# the system's commit for some seconds, so it runs alone, which also keeps the
# runner's memory limit off it.
if(WIN32)
  target_sources(test_core_bridge PRIVATE tests/test_commit_past_limit_windows.cpp)
  add_test(NAME core.commit_past_limit_windows COMMAND test_core_bridge commit_past_limit_windows)
  set_tests_properties(core.commit_past_limit_windows PROPERTIES
    RUN_SERIAL TRUE SKIP_RETURN_CODE 77 TIMEOUT 120)
endif()
