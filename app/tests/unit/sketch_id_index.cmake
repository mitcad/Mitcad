# SPDX-License-Identifier: MIT
# The index of a sketch's points and curves by id (mitcad#4966): plain Qt
# Core, the header alone.
target_sources(test_app PRIVATE tests/sketch_id_index.cpp sketch/IdIndex.hpp)
