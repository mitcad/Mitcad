# SPDX-License-Identifier: MIT
# Measure's Thread row (mitcad#4533): the threads query's entry of a face
# or of a piece of it a later feature split off: plain Qt Core.
target_sources(test_app PRIVATE tests/thread_of_face.cpp commands/ThreadOfFace.cpp commands/ThreadOfFace.hpp)
