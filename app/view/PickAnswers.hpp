// SPDX-License-Identifier: MIT
#pragma once

// What a pick asks of the displayed objects under the cursor (which body an
// object stands for, which body a selection overlay covers: setPickSources
// and setPickCovers in PickContext.hpp), each object asked once per pick
// (mitcad#6227). The rules that order a pick's hits ask it for each hit, one
// of them for each hit of each face, and the view answers by going through
// every object it shows. A place in a dense assembly has well over a
// thousand hits on some tens of objects, so one pick took most of a second.
//
// Cleared as a pick's hits are ordered anew: what is displayed does not
// change within a pick, but may between two.
//
// Plain C++, for app.unit.

#include <cstddef>
#include <unordered_map>

namespace mitcad {

template <class Object, class Answer>
class PickAnswers {
public:
  // The object's answer: `ask()`, called only the first time the object is
  // asked about since clear(). A null answer is an answer like any other.
  template <class Ask>
  Answer of(const Object* object, Ask&& ask) {
    if (const auto known = m_answers.find(object); known != m_answers.end()) {
      return known->second;
    }
    const Answer answer = ask();
    m_answers.emplace(object, answer);
    return answer;
  }

  void clear() { m_answers.clear(); }

  // How many objects were asked about since clear() (pickCost, mitcad#5721).
  std::size_t asked() const { return m_answers.size(); }

private:
  std::unordered_map<const Object*, Answer> m_answers;
};

} // namespace mitcad
