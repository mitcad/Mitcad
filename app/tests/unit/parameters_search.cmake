# SPDX-License-Identifier: MIT
# The Parameters window's Search across its tabs (mitcad#4492): the Form
# tab's and the Tables tab's matches and the tab a search opens. Plain Qt
# Core; framework/Numbers.cpp is in test_app already.
target_sources(test_app PRIVATE tests/parameters_search.cpp browser/ParametersSearch.cpp
               browser/ParametersSearch.hpp forms/FormData.cpp forms/FormData.hpp)
