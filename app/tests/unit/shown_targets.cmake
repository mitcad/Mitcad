# SPDX-License-Identifier: MIT
# The bodies a new Join or Intersect works on while none is picked: those
# shown when the panel opened (mitcad#8054), and the participants that the
# shared operation rows store, with the model's answers given in the test.
target_sources(test_app PRIVATE tests/shown_targets.cpp framework/ShownTargets.cpp framework/ShownTargets.hpp
               commands/OperationFields.cpp commands/OperationFields.hpp)
