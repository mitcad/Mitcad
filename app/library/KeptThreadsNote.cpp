// SPDX-License-Identifier: MIT
#include "KeptThreadsNote.hpp"

#include "../framework/NoticeLevel.hpp"

namespace mitcad {

KeptThreadsNote::KeptThreadsNote(QWidget* parent) : QLabel(parent) {
  setWordWrap(true);
  setTextFormat(Qt::RichText);
  hide();
}

bool KeptThreadsNote::say(const QString& words) {
  if (words == m_words) {
    return false;
  }
  m_words = words;
  setText(words.isEmpty() ? QString()
                          : QStringLiteral("%1&nbsp;<b>%2:</b> %3")
                                .arg(noticeIconHtml(NoticeLevel::Warning), noticeLevelWord(NoticeLevel::Warning),
                                     words.toHtmlEscaped()));
  setAccessibleName(words.isEmpty() ? QString() : noticeLevelText(NoticeLevel::Warning, words));
  setVisible(!words.isEmpty());
  return true;
}

} // namespace mitcad
