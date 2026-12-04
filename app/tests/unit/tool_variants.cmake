# SPDX-License-Identifier: MIT
# The tool families' chosen variants (mitcad#3202): a choice kept for the
# session, remembered in the settings only while Remember variants is on,
# shown by the toolbar only while Share variants with toolbar is on, a
# toolbar choice taken only then: plain Qt Core.
target_sources(test_app PRIVATE tests/tool_variants.cpp framework/ToolVariants.cpp framework/ToolVariants.hpp)
