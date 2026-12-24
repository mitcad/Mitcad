# SPDX-License-Identifier: MIT
# The lines about comments as an agent's ui_log gives them, without their
# texts (mitcad#6100). mcp/LogRing.cpp is in test_app already
# (debug_log.cmake).
target_sources(test_app PRIVATE tests/agent_log_text.cpp)
