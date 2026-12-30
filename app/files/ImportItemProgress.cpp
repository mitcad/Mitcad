// SPDX-License-Identifier: MIT
#include "ImportItemProgress.hpp"

#include <algorithm>

#include <QCoreApplication>
#include <QRegularExpression>

namespace mitcad {
namespace {

// The file's texts in the context ImportItemProgress, where lupdate records
// them too.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(ImportItemProgress)
};

const QRegularExpression& itemStart() {
  static const QRegularExpression pattern(QStringLiteral(R"(^import: \[[0-9.]+\] item ([0-9]+): (.*)$)"));
  return pattern;
}

const QRegularExpression& itemComponent() {
  static const QRegularExpression pattern(QStringLiteral(R"(^import: \[[0-9.]+\] item component: (.+)$)"));
  return pattern;
}

const QRegularExpression& itemDocument() {
  static const QRegularExpression pattern(QStringLiteral(R"(^import: \[[0-9.]+\] item document: (.+)$)"));
  return pattern;
}

const QRegularExpression& itemDone() {
  static const QRegularExpression pattern(
      QStringLiteral(R"(^import: \[[0-9.]+\] (.+): (parametric|partial|failed|fallback|skipped) in [0-9.]+ s$)"));
  return pattern;
}

} // namespace

ImportItemProgress::Line ImportItemProgress::read(const QString& line) {
  if (line.startsWith(QStringLiteral("import-items "))) {
    // A corrected count is taken where it is larger (mitcad#2635): the
    // total never shrinks under the items already done.
    m_items = std::max(m_items, line.mid(13).toInt());
    return Line::Items;
  }
  if (const QRegularExpressionMatch match = itemComponent().match(line); match.hasMatch()) {
    m_component = match.captured(1);
    return Line::Component;
  }
  if (const QRegularExpressionMatch match = itemDocument().match(line); match.hasMatch()) {
    m_design = match.captured(1);
    return Line::Document;
  }
  if (const QRegularExpressionMatch match = itemStart().match(line); match.hasMatch()) {
    m_position = match.captured(1).toInt();
    m_current = match.captured(2);
    // (Its document's and its component's lines follow, when it has them.)
    m_component.clear();
    m_design.clear();
    return Line::Start;
  }
  if (const QRegularExpressionMatch match = itemDone().match(line); match.hasMatch()) {
    ++m_done;
    m_lastDone = QStringLiteral("%1 %2").arg(match.captured(1), match.captured(2));
    return Line::Done;
  }
  return Line::Other;
}

void ImportItemProgress::startPart() {
  m_position = 0;
  m_current.clear();
  m_component.clear();
  m_design.clear();
}

int ImportItemProgress::shown() const { return std::clamp(m_done + 1, 1, std::max(m_items, 1)); }

QString ImportItemProgress::text() const {
  if (m_items <= 0) {
    return QString();
  }
  if (m_current.isEmpty()) {
    return Text::tr("Timeline item %1 of %2").arg(shown()).arg(m_items);
  }
  // An item of a document the design refers to names that design
  // (mitcad#2635), so the count going on past the design's own items is
  // clear.
  if (!m_design.isEmpty()) {
    if (m_component.isEmpty()) {
      return Text::tr("Timeline item %1 of %2: %3, design %4").arg(shown()).arg(m_items).arg(m_current, m_design);
    }
    return Text::tr("Timeline item %1 of %2: %3, component %4, design %5")
        .arg(shown())
        .arg(m_items)
        .arg(m_current, m_component, m_design);
  }
  if (m_component.isEmpty()) {
    return Text::tr("Timeline item %1 of %2: %3").arg(shown()).arg(m_items).arg(m_current);
  }
  return Text::tr("Timeline item %1 of %2: %3, component %4").arg(shown()).arg(m_items).arg(m_current, m_component);
}

QString ImportItemProgress::partText(int part, int parts, const QString& file) const {
  if (m_current.isEmpty()) {
    return Text::tr("Component %1 of %2: %3").arg(part).arg(parts).arg(file);
  }
  return Text::tr("Component %1 of %2: %3, item %4 of its timeline: %5")
      .arg(part)
      .arg(parts)
      .arg(file)
      .arg(std::max(m_position, 1))
      .arg(m_current);
}

QString importRunNote(const QString& line, const QString& file) {
  // "import: [<s>] <text>", compared as text: the trace of a large package
  // has millions of lines.
  if (!line.startsWith(QLatin1String("import: ["))) {
    return QString();
  }
  const qsizetype end = line.indexOf(QLatin1String("] "));
  if (end < 0) {
    return QString();
  }
  const QString text = line.mid(end + 2);
  if (text.startsWith(QLatin1String("peak memory "))) {
    return text;
  }
  if (!text.startsWith(file + QStringLiteral(": try "))) {
    return QString();
  }
  // Not the line each half minute of a try, "try 1 at timeline item 120".
  const QString note = text.mid(file.size() + 2);
  const QString phase = note.section(QLatin1Char(' '), 2);
  return phase.startsWith(QLatin1String("starts")) || phase.startsWith(QLatin1String("ended")) ||
                 phase.startsWith(QLatin1String("made no progress"))
             ? note
             : QString();
}

} // namespace mitcad
