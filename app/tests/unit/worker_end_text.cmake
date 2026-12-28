# SPDX-License-Identifier: MIT
# How a worker process ended, in the log (mitcad#7060): the words, and that
# every source which starts a worker and reads its end writes them.
target_sources(test_app PRIVATE tests/worker_end_text.cpp framework/WorkerEndText.hpp)
set_property(SOURCE tests/worker_end_text.cpp APPEND PROPERTY
  COMPILE_DEFINITIONS "MITCAD_WORKER_END_SOURCES=\"${CMAKE_CURRENT_SOURCE_DIR}\"")
