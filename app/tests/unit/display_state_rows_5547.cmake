# SPDX-License-Identifier: MIT
# A drawing view of a Display State (mitcad#5547): the rows of its Shows
# list the state's bodies check, by their occurrence path from the
# drawing's component (drawings/DrawingTools, plain Qt Core).
target_sources(test_app PRIVATE tests/display_state_rows_5547.cpp drawings/DrawingTools.cpp drawings/DrawingTools.hpp
                                framework/LengthUnits.cpp framework/LengthUnits.hpp
                                drawings/DrawingTemplates.cpp drawings/DrawingTemplates.hpp)
