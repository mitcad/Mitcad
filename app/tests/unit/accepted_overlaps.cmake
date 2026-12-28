# SPDX-License-Identifier: MIT
# The accepted overlaps in the Interference panel's result (mitcad#7242): the
# folded group, a grown pair, the summary, the rows' commands, the text
# copied, and an answer with two bodies checked again. Qt Core and OCCT
# shapes; the sources are interference_result.cmake's too.
target_sources(test_app PRIVATE tests/accepted_overlaps.cpp commands/InterferenceResult.cpp
               commands/InterferenceResult.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp framework/ModelMessages.cpp
               framework/ModelMessages.hpp framework/ModelMessageTemplates.cpp)
