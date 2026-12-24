# SPDX-License-Identifier: MIT
# Warn when no component is grounded (mitcad#6027): the preference, off by
# default, the rule an open applies and the warning's text; plain Qt Core
# over a DocumentSnapshot (whose sources document_snapshot.cmake gives
# test_app).
target_sources(test_app PRIVATE tests/grounded_warning_6027.cpp browser/GroundedWarning.cpp
               browser/GroundedWarning.hpp)
