# SPDX-License-Identifier: MIT
# A solve's progress line with Cancel beside it (mitcad#6426): the work's
# next progress line and its "Canceling …" take its place, a hint does not;
# a message with another button still waits, and its buttons still run their
# own actions (MessageCenter; what MessageBand.cpp needs comes with
# tests/unit/message_band_time.cmake).
target_sources(test_app PRIVATE tests/simulation_progress_cancel.cpp framework/MessageLog.cpp
               framework/MessageLog.hpp framework/MessageBand.cpp framework/MessageBand.hpp)
