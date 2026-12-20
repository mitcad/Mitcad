// SPDX-License-Identifier: MIT
#include "drawings/DraftTextEditor.hpp"

#include <algorithm>
#include <utility>

#include <QChar>
#include <QColor>
#include <QDebug>
#include <QFocusEvent>
#include <QFont>
#include <QFontMetrics>
#include <QFontMetricsF>
#include <QJsonDocument>
#include <QJsonValue>
#include <QKeyEvent>
#include <QKeySequence>
#include <QList>
#include <QStringList>
#include <QTextBlock>
#include <QTextBlockFormat>
#include <QTextCharFormat>
#include <QTextCursor>
#include <QTextDocument>
#include <QTextFormat>
#include <QTextFragment>
#include <QTextOption>
#include <QVariant>

namespace mitcad::drawings {
namespace {

// Where a block keeps its paragraph's properties and a piece of text its
// span's format, as the model gave them (JSON without the letters), so that
// what is typed takes them and they are given back as they were.
constexpr int ParagraphProperty = QTextFormat::UserProperty + 1;
constexpr int SpanProperty = QTextFormat::UserProperty + 2;

// A stack's parts' height over its span's, as the drawing has it.
constexpr double StackSize = 0.7;

// A multiline text's line pitch over its height, as the drawing has it.
constexpr double LinePitch = 5.0 / 3.0;

QString compact(const QJsonObject& object) {
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

QJsonObject parsed(const QVariant& value) {
  const QString text = value.toString();
  if (text.isEmpty()) {
    return {};
  }
  return QJsonDocument::fromJson(text.toUtf8()).object();
}

QChar separatorOf(const QString& kind) {
  if (kind == QLatin1String("diagonal")) {
    return QLatin1Char('#');
  }
  if (kind == QLatin1String("tolerance")) {
    return QLatin1Char('^');
  }
  return QLatin1Char('/');
}

QTextOption::TabType tabType(const QString& kind) {
  if (kind == QLatin1String("center")) {
    return QTextOption::CenterTab;
  }
  if (kind == QLatin1String("right")) {
    return QTextOption::RightTab;
  }
  if (kind == QLatin1String("decimal")) {
    return QTextOption::DelimiterTab;
  }
  return QTextOption::LeftTab;
}

Qt::Alignment alignmentOf(const QString& align) {
  if (align == QLatin1String("center")) {
    return Qt::AlignHCenter;
  }
  if (align == QLatin1String("right")) {
    return Qt::AlignRight;
  }
  return Qt::AlignLeft;
}

double number(const QJsonObject& object, const char* key, double otherwise = 0.0) {
  const QJsonValue value = object.value(QLatin1String(key));
  return value.isDouble() ? value.toDouble() : otherwise;
}

} // namespace

DraftTextEditor::DraftTextEditor(QWidget* parent) : QTextEdit(parent) {
  setObjectName(QStringLiteral("draftTextEditor"));
  setAccessibleName(tr("Drafting text"));
  const QString give = QKeySequence(Qt::CTRL | Qt::Key_Return).toString(QKeySequence::NativeText);
  setToolTip(tr("Enter starts a new line; %1 gives the text; Esc closes").arg(give));
  setLineWrapMode(QTextEdit::NoWrap);
  setTabChangesFocus(true);
  // Pasted text takes the formatting where the caret is.
  setAcceptRichText(false);
  hide();
}

void DraftTextEditor::setConverters(ToParagraphs toParagraphs, ToCodes toCodes) {
  m_toParagraphs = std::move(toParagraphs);
  m_toCodes = std::move(toCodes);
}

double DraftTextEditor::unit() const {
  return std::max(1.0, QFontMetricsF(font()).capHeight());
}

QTextCharFormat DraftTextEditor::spanFormat(const QJsonObject& span) const {
  QTextCharFormat format;
  const QString family = span.value(QStringLiteral("font")).toString();
  if (!family.isEmpty()) {
    format.setFontFamilies(QStringList{family});
  }
  format.setFontWeight(span.value(QStringLiteral("bold")).toBool() ? QFont::Bold : QFont::Normal);
  format.setFontItalic(span.value(QStringLiteral("italic")).toBool());
  const double base = font().pointSizeF();
  if (base > 0.0) {
    double size = base * number(span, "height", 1.0);
    if (span.contains(QStringLiteral("stack"))) {
      size *= StackSize;
    }
    format.setFontPointSize(std::clamp(size, base * 0.4, base * 4.0));
  }
  format.setFontUnderline(span.value(QStringLiteral("underline")).toBool());
  format.setFontOverline(span.value(QStringLiteral("overline")).toBool());
  format.setFontStrikeOut(span.value(QStringLiteral("strike")).toBool());
  const QColor color = QColor::fromString(span.value(QStringLiteral("rgb")).toString());
  if (color.isValid()) {
    format.setForeground(color);
  }
  format.setProperty(SpanProperty, compact(span));
  return format;
}

void DraftTextEditor::showParagraphs(const QJsonArray& list) {
  clear();
  setCurrentCharFormat(QTextCharFormat());
  QTextCursor cursor(document());
  const double u = unit();
  bool first = true;
  for (const QJsonValue& value : list) {
    QJsonObject paragraph = value.toObject();
    const QJsonArray spans = paragraph.take(QStringLiteral("spans")).toArray();
    QTextBlockFormat block;
    block.setAlignment(alignmentOf(paragraph.value(QStringLiteral("align")).toString()));
    block.setLeftMargin(number(paragraph, "left") * u);
    block.setTextIndent(number(paragraph, "first") * u);
    block.setRightMargin(number(paragraph, "right") * u);
    block.setTopMargin(number(paragraph, "before") * u);
    block.setBottomMargin(number(paragraph, "after") * u);
    QList<QTextOption::Tab> tabs;
    for (const QJsonValue& t : paragraph.value(QStringLiteral("tabs")).toArray()) {
      const QJsonObject tab = t.toObject();
      tabs.append(QTextOption::Tab(number(tab, "at") * u, tabType(tab.value(QStringLiteral("kind")).toString()),
                                   QLatin1Char('.')));
    }
    block.setTabPositions(tabs);
    const QJsonObject spacing = paragraph.value(QStringLiteral("spacing")).toObject();
    if (!spacing.isEmpty()) {
      const double factor = number(spacing, "factor", 1.0);
      if (spacing.value(QStringLiteral("style")).toString() == QLatin1String("exactly")) {
        block.setLineHeight(u * LinePitch * factor, QTextBlockFormat::FixedHeight);
      } else {
        block.setLineHeight(factor * 100.0, QTextBlockFormat::ProportionalHeight);
      }
    }
    block.setProperty(ParagraphProperty, compact(paragraph));
    if (first) {
      cursor.setBlockFormat(block);
      first = false;
    } else {
      cursor.insertBlock(block);
    }
    for (const QJsonValue& s : spans) {
      QJsonObject span = s.toObject();
      const QString text = span.take(QStringLiteral("text")).toString();
      cursor.insertText(text, spanFormat(span));
    }
  }
}

QJsonArray DraftTextEditor::paragraphs() const {
  QJsonArray out;
  for (QTextBlock block = document()->begin(); block.isValid(); block = block.next()) {
    QJsonObject paragraph = parsed(block.blockFormat().property(ParagraphProperty));
    QJsonArray spans;
    for (auto it = block.begin(); !it.atEnd(); ++it) {
      const QTextFragment fragment = it.fragment();
      if (!fragment.isValid()) {
        continue;
      }
      QJsonObject span = parsed(fragment.charFormat().property(SpanProperty));
      span.remove(QStringLiteral("rgb"));
      QString text = fragment.text();
      // A line break typed with Shift+Enter is a new paragraph too.
      text.replace(QChar::LineSeparator, QLatin1Char('\n'));
      if (span.contains(QStringLiteral("stack"))) {
        // A stack's parts as they now read on either side of its
        // separator; without the separator its letters are plain.
        QJsonObject stack = span.value(QStringLiteral("stack")).toObject();
        const qsizetype at = text.indexOf(separatorOf(stack.value(QStringLiteral("kind")).toString()));
        if (at >= 0) {
          stack.insert(QStringLiteral("top"), text.left(at));
          stack.insert(QStringLiteral("bottom"), text.mid(at + 1));
          span.insert(QStringLiteral("stack"), stack);
        } else {
          span.remove(QStringLiteral("stack"));
        }
      }
      span.insert(QStringLiteral("text"), text);
      spans.append(span);
    }
    paragraph.insert(QStringLiteral("spans"), spans);
    out.append(paragraph);
  }
  return out;
}

void DraftTextEditor::open(QWidget* parent, const QPoint& at, const QString& text, bool rich) {
  if (parent != parentWidget()) {
    setParent(parent);
  }
  m_given = text;
  m_rich = false;
  if (rich && m_toParagraphs && m_toCodes) {
    const QJsonArray given = m_toParagraphs(text);
    // A text the model could not turn into paragraphs is shown as typed.
    m_rich = !given.isEmpty() || text.isEmpty();
    if (m_rich) {
      showParagraphs(given);
    }
  }
  if (!m_rich) {
    clear();
    setCurrentCharFormat(QTextCharFormat());
    setPlainText(text);
  }
  document()->setModified(false);
  selectAll();
  // Room for a few lines of about thirty letters, inside the parent.
  const QFontMetrics metrics(font());
  const QSize size(metrics.horizontalAdvance(QLatin1Char('M')) * 30, metrics.lineSpacing() * 4 + 12);
  QPoint place = at;
  if (parent != nullptr) {
    place.setX(std::max(0, std::min(place.x(), parent->width() - size.width())));
    place.setY(std::max(0, std::min(place.y(), parent->height() - size.height())));
  }
  setGeometry(QRect(place, size));
  m_open = true;
  show();
  raise();
  setFocus(Qt::OtherFocusReason);
  qDebug().noquote() << QStringLiteral("Drafting text editor opened at %1,%2%3")
                            .arg(place.x())
                            .arg(place.y())
                            .arg(m_rich ? QStringLiteral(" formatted") : QString());
}

void DraftTextEditor::dismiss() {
  if (!m_open) {
    return;
  }
  m_open = false;
  hide();
}

void DraftTextEditor::commit() {
  if (!m_open) {
    return;
  }
  const int lines = document()->blockCount();
  QString text;
  if (!m_rich) {
    text = toPlainText();
  } else if (!document()->isModified()) {
    // Unchanged: the text as it was given, its codes as they were.
    text = m_given;
  } else {
    text = m_toCodes(paragraphs());
    // Codes the model could not make: the letters as typed.
    if (text.isEmpty()) {
      text = toPlainText();
    }
  }
  dismiss();
  qDebug().noquote() << QStringLiteral("Drafting text editor gave %1 lines").arg(lines);
  emit committed(text);
}

void DraftTextEditor::keyPressEvent(QKeyEvent* event) {
  const bool enter = event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter;
  if (enter && (event->modifiers() & Qt::ControlModifier) != 0) {
    commit();
    return;
  }
  if (event->key() == Qt::Key_Escape) {
    dismiss();
    qDebug().noquote() << QStringLiteral("Drafting text editor closed");
    emit cancelled();
    return;
  }
  // Letters typed right after a stack go on in its span's format, not into
  // its lower part.
  if (m_rich && !event->text().isEmpty() && event->text().at(0).isPrint() && !textCursor().hasSelection()) {
    const QTextCursor caret = textCursor();
    QJsonObject span = parsed(caret.charFormat().property(SpanProperty));
    if (span.contains(QStringLiteral("stack"))) {
      QTextCursor next(caret);
      next.movePosition(QTextCursor::NextCharacter, QTextCursor::KeepAnchor);
      const bool atItsEnd = caret.atBlockEnd() || parsed(next.charFormat().property(SpanProperty)) != span;
      if (atItsEnd) {
        span.remove(QStringLiteral("stack"));
        setCurrentCharFormat(spanFormat(span));
      }
    }
  }
  QTextEdit::keyPressEvent(event);
}

void DraftTextEditor::focusOutEvent(QFocusEvent* event) {
  QTextEdit::focusOutEvent(event);
  // A click elsewhere gives the text; a popup (the context menu) or the
  // window losing the focus does not.
  if (event->reason() == Qt::MouseFocusReason) {
    commit();
  }
}

} // namespace mitcad::drawings
