# SPDX-License-Identifier: MIT
# What Show Unconstrained Profile Curves says of a conflicting sketch and of
# a sketch whose solve failed (mitcad#3915): plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_profile_verdict.cpp sketch/SketchProfileVerdict.cpp
               sketch/SketchProfileVerdict.hpp)
