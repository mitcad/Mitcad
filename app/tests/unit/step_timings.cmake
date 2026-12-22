# SPDX-License-Identifier: MIT
# The timed parts noted on a UI test driver's step (mitcad#5772,
# framework/StepTimings.hpp, header only): the parts of at least 50 ms, the
# costliest first, a part's count, at most six; plain Qt Core.
target_sources(test_app PRIVATE tests/step_timings.cpp framework/StepTimings.hpp)
