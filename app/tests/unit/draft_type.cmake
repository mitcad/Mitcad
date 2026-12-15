# SPDX-License-Identifier: MIT
# Draft's Type (mitcad#4618) on a command state: Fixed Plane or Parting
# Line, the type a saved draft opens in and where its pull direction loads
# from, and the parting line's options in the definition.
target_sources(test_app PRIVATE tests/draft_type.cpp commands/DraftType.cpp commands/DraftType.hpp
               framework/Command.cpp framework/Command.hpp)
