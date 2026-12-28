# SPDX-License-Identifier: MIT
# The profiles and curves Replace Component marked (mitcad#7075), left out of
# the definition an edit panel opens: plain Qt Core.
target_sources(test_app PRIVATE tests/missing_inputs.cpp framework/MissingInputs.cpp framework/MissingInputs.hpp)
