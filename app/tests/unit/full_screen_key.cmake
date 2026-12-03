# SPDX-License-Identifier: MIT
# View › Full Screen's default key that gives way to a key the user bound
# (mitcad#3100, CommandDef::defaultKeyYields): the registry's keys,
# conflicts and saved settings.
target_sources(test_app PRIVATE tests/full_screen_key.cpp framework/CommandRegistry.cpp framework/Command.cpp
               framework/CommandSearchRank.cpp framework/CommandLayout.cpp)
