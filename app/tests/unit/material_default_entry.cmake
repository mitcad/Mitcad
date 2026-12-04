# SPDX-License-Identifier: MIT
# The Material and Appearance tools' Default entry on bodies made from
# another body (mitcad#3158): plain Qt Core.
target_sources(test_app PRIVATE tests/material_default_entry.cpp commands/MaterialBinding.cpp
               commands/MaterialBinding.hpp browser/OptionMapping.cpp)
