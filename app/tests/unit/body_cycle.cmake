# SPDX-License-Identifier: MIT
# Cycle Bodies (mitcad#3251): every shown placement once in the Browser's
# order, repeated and nested ones each on their own; hidden, isolated-out and
# deleted placements skipped; the press after the last ends the cycle; the
# three steps' looks, each placement's own look again once it ends.
target_sources(test_app PRIVATE tests/body_cycle.cpp framework/BodyCycle.cpp framework/BodyCycle.hpp)
