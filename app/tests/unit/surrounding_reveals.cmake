# SPDX-License-Identifier: MIT
# Show Surrounding Bodies' toggles (mitcad#3114): each clicked body's toggle
# shows and hides again exactly its hidden bodies, a body two toggles show
# stays until both are off.
target_sources(test_app PRIVATE tests/surrounding_reveals.cpp framework/SurroundingReveals.cpp
                                framework/SurroundingReveals.hpp)
