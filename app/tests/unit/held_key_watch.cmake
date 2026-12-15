# SPDX-License-Identifier: MIT
# A held key's repeats (mitcad#4711): a release and a press at one time, or
# a press Qt marks, repeat; a real release and a later press, another key
# and synthesized events without a time do not.
target_sources(test_app PRIVATE tests/held_key_watch.cpp framework/HeldKeyWatch.cpp framework/HeldKeyWatch.hpp)
