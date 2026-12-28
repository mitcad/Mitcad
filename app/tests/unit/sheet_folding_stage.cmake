# SPDX-License-Identifier: MIT
# The sheet_folding query's answer as the Folding panel uses it
# (mitcad#6759): sheet/FoldingStage.cpp without a window.
target_sources(test_app PRIVATE tests/sheet_folding_stage.cpp sheet/FoldingStage.cpp sheet/FoldingStage.hpp
               framework/Language.cpp framework/Language.hpp)
