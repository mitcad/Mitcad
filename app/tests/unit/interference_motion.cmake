# SPDX-License-Identifier: MIT
# Interference over a motion (mitcad#7238): the rows of an answer, the
# panel's inputs on a model of the test's own, and the slider that marks a
# motion's bad ranges. (The colors, framework/Theme.cpp, are in test_app.)
target_sources(test_app PRIVATE tests/interference_motion.cpp commands/InterferenceMotion.cpp
               commands/InterferenceMotion.hpp commands/InterferenceMotionInputs.cpp
               commands/InterferenceMotionInputs.hpp commands/InterferenceResult.cpp commands/InterferenceResult.hpp
               commands/JointMotions.cpp commands/JointMotions.hpp framework/Command.cpp framework/Command.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp framework/MarkedSlider.cpp
               framework/MarkedSlider.hpp framework/ModelMessages.cpp framework/ModelMessages.hpp
               framework/ModelMessageTemplates.cpp)
