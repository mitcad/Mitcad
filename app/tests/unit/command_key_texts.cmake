# SPDX-License-Identifier: MIT
# Keys in the interface's texts (mitcad#7257): the hints and labels that name
# Extrude or Construction follow its key, the main Enter key's one name, the
# modifiers' names. Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/command_key_texts.cpp framework/CommandKeyTexts.cpp
               framework/CommandKeyTexts.hpp framework/KeyNames.hpp framework/CommandRegistry.cpp
               framework/Command.cpp framework/CommandSearchRank.cpp framework/CommandLayout.cpp
               framework/Language.cpp framework/Language.hpp)
