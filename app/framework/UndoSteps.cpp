// SPDX-License-Identifier: MIT
#include "UndoSteps.hpp"

#include <algorithm>
#include <utility>

namespace mitcad {

namespace {

// How many cancelled undos one roll-back tries again.
constexpr int kCancelledAgain = 3;

} // namespace

UndoSteps::UndoSteps(Run run, Depth depth, Cancelled cancelled)
    : m_run(std::move(run)), m_depth(std::move(depth)), m_cancelled(std::move(cancelled)) {
  m_start = m_depth();
}

UndoSteps::UndoSteps(int start, Run run, Depth depth, Cancelled cancelled)
    : m_start(start), m_run(std::move(run)), m_depth(std::move(depth)), m_cancelled(std::move(cancelled)) {}

int UndoSteps::steps() const { return m_start < 0 ? 0 : std::max(m_depth() - m_start, 0); }

int UndoSteps::rollBack() const {
  const int made = steps();
  int undone = 0;
  int again = kCancelledAgain;
  while (undone < made) {
    if (m_run(dropCommand())) {
      ++undone;
    } else if (!m_cancelled || !m_cancelled() || again-- <= 0) {
      break;
    }
  }
  return undone;
}

bool UndoSteps::merge(const QString& label, bool nameSingle) const {
  const int made = steps();
  if (made < (nameSingle ? 1 : 2)) {
    return false;
  }
  return m_run({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                {QStringLiteral("depth"), m_start},
                {QStringLiteral("label"), label}});
}

QJsonObject UndoSteps::dropCommand() {
  return {{QStringLiteral("cmd"), QStringLiteral("undo")}, {QStringLiteral("keep_redo"), false}};
}

} // namespace mitcad
