# SPDX-License-Identifier: MIT
# What the BUILD commands read of the design after each part placed
# (mitcad#6088): plain Qt Core and the command context's interface.
target_sources(test_app PRIVATE tests/build_design_read.cpp build/DesignRead.cpp build/DesignRead.hpp
               framework/Command.cpp framework/Command.hpp)
