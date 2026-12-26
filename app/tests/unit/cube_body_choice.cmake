# SPDX-License-Identifier: MIT
# A body refused as the orientation cube (mitcad#6510): the level and the
# words for each reason, over a model of one body whose shape is a box, an
# edge, missing or throws.
target_sources(test_app PRIVATE tests/cube_body_choice.cpp view/CubeBodyChoice.cpp view/CubeBodyChoice.hpp
  view/CubeBody.cpp view/CubeBody.hpp framework/Command.cpp framework/Command.hpp
  framework/NoticeLevel.cpp framework/NoticeLevel.hpp)
target_link_libraries(test_app PRIVATE TKMesh TKPrim TKTopAlgo)
