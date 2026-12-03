# SPDX-License-Identifier: MIT
# The Parameters window's message line after the empty row's draft is typed
# in again (mitcad#3049): the draft's own refusal goes, other lines stay;
# plain Qt Core.
target_sources(test_app PRIVATE tests/parameter_draft_message.cpp browser/ParameterDraftMessage.cpp
                                browser/ParameterDraftMessage.hpp)
