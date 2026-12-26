# SPDX-License-Identifier: MIT
# Drive Joint's and Motion Link's availability (mitcad#6427): the joints'
# free motions read without the degrees of freedom, on a model of the
# test's own.
target_sources(test_app PRIVATE tests/joint_motions_6427.cpp commands/JointMotions.cpp commands/JointMotions.hpp
               framework/Command.cpp framework/Command.hpp)
