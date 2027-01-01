# SPDX-License-Identifier: MIT
# Which component an occurrence path belongs to, the tree read at most once
# (mitcad#8052): plain Qt Core and the command context's interface.
target_sources(test_app PRIVATE tests/occurrence_components.cpp build/OccurrenceComponents.cpp
               build/OccurrenceComponents.hpp)
