// SPDX-License-Identifier: MIT
#include "drawings/DraftTextEditor.hpp"

#include <algorithm>
#include <optional>
#include <utility>

#include <QApplication>
#include <QChar>
#include <QColor>
#include <QDebug>
#include <QEvent>
#include <QFocusEvent>
#include <QFont>
#include <QFontMetrics>
#include <QFontMetricsF>
#include <QJsonDocument>
#include <QJsonValue>
#include <QKeyEvent>
#include <QKeySequence>
#include <QList>
#include <QRegularExpression>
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

#include "../framework/KeyPosition.hpp"
#include "DraftTextToolbar.hpp"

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

// A length of a paragraph, left out at 0 as the model has it.
void setNumber(QJsonObject& object, const char* key, double value) {
  if (value == 0.0) {
    object.remove(QLatin1String(key));
  } else {
    object.insert(QLatin1String(key), value);
  }
}

// How far a list's text stands from its markers, in heights of the text:
// room for two digits.
constexpr double ListIndent = 3.0;

using List = DraftTextEditor::List;

// A list's item: what its marker is, which one, and how many letters the
// marker and its tab take. The marker is the paragraph's letters before a
// tab, hanging left of the text.
struct ListItem {
  List list = List::None;
  int at = 0;
  int length = 0;
};

ListItem listItem(const QTextBlock& block) {
  static const QRegularExpression marker(QStringLiteral("^(?:\\x{2022}|(\\d{1,4})[.)]|([A-Za-z]{1,2})[.)])\\t"));
  if (number(parsed(block.blockFormat().property(ParagraphProperty)), "first") >= 0.0) {
    return {};
  }
  const QRegularExpressionMatch match = marker.match(block.text());
  if (!match.hasMatch()) {
    return {};
  }
  const int length = static_cast<int>(match.capturedLength());
  if (match.capturedLength(1) > 0) {
    return {List::Numbers, match.captured(1).toInt(), length};
  }
  if (match.capturedLength(2) > 0) {
    int at = 0;
    for (const QChar letter : match.captured(2).toLower()) {
      at = at * 26 + (letter.unicode() - u'a' + 1);
    }
    return {List::Letters, at, length};
  }
  return {List::Bullets, 0, length};
}

// The marker of a list's item: a bullet, `1.`, or `a)` to `z)`, `aa)`….
QString markerOf(List list, int at) {
  if (list == List::Numbers) {
    return QStringLiteral("%1.\t").arg(at);
  }
  if (list == List::Letters) {
    QString letters;
    for (int left = at; left > 0; left = (left - 1) / 26) {
      letters.prepend(QChar(static_cast<char16_t>(u'a' + (left - 1) % 26)));
    }
    return letters + QStringLiteral(")\t");
  }
  return QString(QChar(0x2022)) + QLatin1Char('\t');
}

// The span's key a formatting key turns on and off; empty for another key.
QString formattingKey(const QKeyEvent& event) {
  if ((event.modifiers() & ~(Qt::KeypadModifier | Qt::GroupSwitchModifier)) != Qt::ControlModifier) {
    return {};
  }
  // A layout of another script gives the key by its place (mitcad#5001).
  const int place = keyAtPosition(event);
  switch (place != 0 ? place : event.key()) {
  case Qt::Key_B:
    return QStringLiteral("bold");
  case Qt::Key_I:
    return QStringLiteral("italic");
  case Qt::Key_U:
    return QStringLiteral("underline");
  default:
    return {};
  }
}

// The letters `1/2`, `1#2` or `+0.1^-0.2` as a stack; none when they are
// not on either side of a separator, or have letters a stack's code cannot
// hold.
std::optional<QJsonObject> stackOf(const QString& letters) {
  static const QRegularExpression separator(QStringLiteral("[/#^]"));
  static const QRegularExpression refused(QStringLiteral("[\\\\{};\\t\\x{2028}\\x{2029}]"));
  const qsizetype at = letters.indexOf(separator);
  if (at < 0 || letters.contains(refused)) {
    return std::nullopt;
  }
  const QString top = letters.left(at);
  const QString bottom = letters.mid(at + 1);
  if (top.trimmed().isEmpty() && bottom.trimmed().isEmpty()) {
    return std::nullopt;
  }
  const QChar sign = letters.at(at);
  const QString kind = sign == QLatin1Char('#')   ? QStringLiteral("diagonal")
                       : sign == QLatin1Char('^') ? QStringLiteral("tolerance")
                                                  : QStringLiteral("bar");
  return QJsonObject{
      {QStringLiteral("top"), top}, {QStringLiteral("bottom"), bottom}, {QStringLiteral("kind"), kind}};
}

} // namespace

DraftTextEditor::DraftTextEditor(QWidget* parent) : QTextEdit(parent) {
  setObjectName(QStringLiteral("draftTextEditor"));
  setAccessibleName(tr("Drafting text"));
  const QString give = QKeySequence(Qt::CTRL | Qt::Key_Return).toString(QKeySequence::NativeText);
  //: %1 a shortcut, %2 a key's name: "Ctrl+Enter gives the text; Esc closes".
  setToolTip(tr("Enter starts a new line; %1 gives the text; %2 closes")
                 .arg(give, QKeySequence(Qt::Key_Escape).toString(QKeySequence::NativeText)));
  setLineWrapMode(QTextEdit::NoWrap);
  setTabChangesFocus(true);
  // Pasted text takes the formatting where the caret is.
  setAcceptRichText(false);
  hide();
}

DraftTextEditor::~DraftTextEditor() { delete m_toolbar.data(); }

void DraftTextEditor::setColors(DraftTextColors colors) { m_colors = std::move(colors); }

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
  // Index color 7 is drawn in the view's ink, white or black: here in the
  // field's.
  if (color.isValid() && span.value(QStringLiteral("color")).toInt(-1) != 7) {
    format.setForeground(color);
  }
  format.setProperty(SpanProperty, compact(span));
  return format;
}

QTextBlockFormat DraftTextEditor::blockFormat(const QJsonObject& paragraph) const {
  const double u = unit();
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
  return block;
}

void DraftTextEditor::showParagraphs(const QJsonArray& list) {
  clear();
  setCurrentCharFormat(QTextCharFormat());
  QTextCursor cursor(document());
  bool first = true;
  for (const QJsonValue& value : list) {
    QJsonObject paragraph = value.toObject();
    const QJsonArray spans = paragraph.take(QStringLiteral("spans")).toArray();
    const QTextBlockFormat block = blockFormat(paragraph);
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
  m_open = true;
  if (m_rich && parent != nullptr) {
    showToolbar(parent, place, size);
  } else if (m_toolbar != nullptr) {
    m_toolbar->hide();
  }
  setGeometry(QRect(place, size));
  show();
  raise();
  setFocus(Qt::OtherFocusReason);
  qDebug().noquote() << QStringLiteral("Drafting text editor opened at %1,%2%3")
                            .arg(place.x())
                            .arg(place.y())
                            .arg(m_rich ? QStringLiteral(" formatted") : QString());
  if (m_rich && m_toolbar != nullptr) {
    m_toolbar->logPlaces();
  }
}

// The toolbar right above the text at `at`, which moves down where there is
// no room for it.
void DraftTextEditor::showToolbar(QWidget* parent, QPoint& at, const QSize& size) {
  if (m_toolbar == nullptr) {
    m_toolbar = new DraftTextToolbar(this, m_colors, parent);
    connect(m_toolbar, &DraftTextToolbar::left, this, &DraftTextEditor::commit);
  } else if (m_toolbar->parentWidget() != parent) {
    m_toolbar->setParent(parent);
  }
  constexpr int gap = 4;
  const QSize bar = m_toolbar->sizeWithin(parent->width());
  at.setY(std::max(0, std::min(std::max(at.y(), bar.height() + gap), parent->height() - size.height())));
  const int x = std::max(0, std::min(at.x(), parent->width() - bar.width()));
  m_toolbar->setGeometry(QRect(QPoint(x, std::max(0, at.y() - gap - bar.height())), bar));
  m_toolbar->refresh();
  m_toolbar->show();
  m_toolbar->raise();
}

void DraftTextEditor::dismiss() {
  if (!m_open) {
    return;
  }
  m_open = false;
  if (m_toolbar != nullptr) {
    m_toolbar->hide();
  }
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

QList<DraftTextEditor::Piece> DraftTextEditor::selectedPieces(bool ends) const {
  QList<Piece> out;
  const QTextCursor caret = textCursor();
  const bool selection = caret.hasSelection();
  const int start = caret.selectionStart();
  const int end = caret.selectionEnd();
  for (QTextBlock block = document()->findBlock(start); block.isValid() && block.position() <= end;
       block = block.next()) {
    for (auto it = block.begin(); !it.atEnd(); ++it) {
      const QTextFragment fragment = it.fragment();
      if (!fragment.isValid()) {
        continue;
      }
      Piece piece{fragment.position(), fragment.position() + fragment.length(),
                  parsed(fragment.charFormat().property(SpanProperty))};
      const bool stack = piece.span.contains(QStringLiteral("stack"));
      if (selection) {
        if (piece.from >= end || piece.to <= start) {
          continue;
        }
        if (!stack) {
          piece.from = std::max(piece.from, start);
          piece.to = std::min(piece.to, end);
        }
      } else if (!stack || (ends ? start < piece.from || start > piece.to
                                   : start <= piece.from || start >= piece.to)) {
        continue;
      }
      out.append(piece);
    }
  }
  return out;
}

QList<QJsonObject> DraftTextEditor::selectedSpans() const {
  QList<QJsonObject> out;
  for (const Piece& piece : selectedPieces()) {
    out.append(piece.span);
  }
  if (out.isEmpty()) {
    out.append(parsed(textCursor().charFormat().property(SpanProperty)));
  }
  return out;
}

void DraftTextEditor::changePieces(const QList<Piece>& pieces, const std::function<void(QJsonObject&)>& change) {
  QTextCursor edit(document());
  edit.beginEditBlock();
  for (const Piece& piece : pieces) {
    QJsonObject span = piece.span;
    change(span);
    edit.setPosition(piece.from);
    edit.setPosition(piece.to, QTextCursor::KeepAnchor);
    edit.setCharFormat(spanFormat(span));
  }
  edit.endEditBlock();
}

void DraftTextEditor::changeSpans(const std::function<void(QJsonObject&)>& change) {
  if (!m_open || !m_rich) {
    return;
  }
  const QList<Piece> pieces = selectedPieces();
  if (pieces.isEmpty()) {
    QJsonObject span = parsed(textCursor().charFormat().property(SpanProperty));
    // What is typed after a stack is not its part.
    span.remove(QStringLiteral("stack"));
    change(span);
    setCurrentCharFormat(spanFormat(span));
  } else {
    changePieces(pieces, change);
  }
  emit formattingChanged();
}

void DraftTextEditor::toggleSpan(const QString& key) {
  const QList<QJsonObject> spans = selectedSpans();
  const bool all =
      std::all_of(spans.begin(), spans.end(), [&key](const QJsonObject& span) { return span.value(key).toBool(); });
  changeSpans([&key, all](QJsonObject& span) {
    if (all) {
      span.remove(key);
    } else {
      span.insert(key, true);
    }
  });
}

void DraftTextEditor::setSpanFont(const QString& family) {
  changeSpans([&family](QJsonObject& span) {
    if (family.isEmpty()) {
      span.remove(QStringLiteral("font"));
    } else {
      span.insert(QStringLiteral("font"), family);
    }
  });
}

void DraftTextEditor::setSpanHeight(double factor) {
  if (!(factor > 0.0)) {
    return;
  }
  changeSpans([factor](QJsonObject& span) {
    span.remove(QStringLiteral("absolute_height"));
    if (factor == 1.0) {
      span.remove(QStringLiteral("height"));
    } else {
      span.insert(QStringLiteral("height"), factor);
    }
  });
}

void DraftTextEditor::setSpanColor(const QJsonValue& color) {
  // The color an index shows as, from the model.
  QString rgb = color.toString();
  if (color.isDouble() && m_toParagraphs && m_toCodes) {
    const QJsonObject letter{{QStringLiteral("text"), QStringLiteral("x")}, {QStringLiteral("color"), color}};
    QJsonArray spans;
    spans.append(letter);
    QJsonArray probe;
    probe.append(QJsonObject{{QStringLiteral("spans"), spans}});
    const QJsonObject shown = m_toParagraphs(m_toCodes(probe)).at(0).toObject();
    const QJsonObject first = shown.value(QStringLiteral("spans")).toArray().at(0).toObject();
    rgb = first.value(QStringLiteral("rgb")).toString();
  }
  changeSpans([&color, &rgb](QJsonObject& span) {
    span.remove(QStringLiteral("color"));
    span.remove(QStringLiteral("rgb"));
    if (color.isDouble() || color.isString()) {
      span.insert(QStringLiteral("color"), color);
      if (!rgb.isEmpty()) {
        span.insert(QStringLiteral("rgb"), rgb);
      }
    }
  });
}

bool DraftTextEditor::isStacked() const {
  const QList<QJsonObject> spans = selectedSpans();
  return std::all_of(spans.begin(), spans.end(),
                     [](const QJsonObject& span) { return span.contains(QStringLiteral("stack")); });
}

bool DraftTextEditor::canStack() const {
  if (!m_rich || !textCursor().hasSelection() || !stackOf(textCursor().selectedText())) {
    return false;
  }
  const QList<QJsonObject> spans = selectedSpans();
  return std::none_of(spans.begin(), spans.end(),
                      [](const QJsonObject& span) { return span.contains(QStringLiteral("stack")); });
}

void DraftTextEditor::toggleStack() {
  if (!m_open || !m_rich) {
    return;
  }
  if (isStacked()) {
    changePieces(selectedPieces(true), [](QJsonObject& span) { span.remove(QStringLiteral("stack")); });
  } else if (canStack()) {
    const QTextCursor caret = textCursor();
    // One piece, in the format of its first letters.
    const Piece whole{caret.selectionStart(), caret.selectionEnd(), selectedSpans().constFirst()};
    const QJsonObject stack = *stackOf(caret.selectedText());
    changePieces({whole}, [&stack](QJsonObject& span) { span.insert(QStringLiteral("stack"), stack); });
  }
  emit formattingChanged();
}

QList<QTextBlock> DraftTextEditor::selectedBlocks() const {
  const QTextCursor caret = textCursor();
  const QTextBlock first = document()->findBlock(caret.selectionStart());
  QTextBlock last = document()->findBlock(caret.selectionEnd());
  // A selection ending before a paragraph's first letter leaves it out.
  if (last != first && caret.selectionEnd() == last.position()) {
    last = last.previous();
  }
  QList<QTextBlock> out;
  for (QTextBlock block = first; block.isValid(); block = block.next()) {
    out.append(block);
    if (block == last) {
      break;
    }
  }
  return out;
}

QList<QJsonObject> DraftTextEditor::selectedParagraphs() const {
  QList<QJsonObject> out;
  for (const QTextBlock& block : selectedBlocks()) {
    out.append(parsed(block.blockFormat().property(ParagraphProperty)));
  }
  return out;
}

void DraftTextEditor::changeParagraphs(const std::function<void(QJsonObject&)>& change) {
  if (!m_open || !m_rich) {
    return;
  }
  QTextCursor edit(document());
  edit.beginEditBlock();
  for (const QTextBlock& block : selectedBlocks()) {
    QJsonObject paragraph = parsed(block.blockFormat().property(ParagraphProperty));
    change(paragraph);
    edit.setPosition(block.position());
    edit.setBlockFormat(blockFormat(paragraph));
  }
  edit.endEditBlock();
  emit formattingChanged();
}

void DraftTextEditor::setParagraphAlign(const QString& align) {
  const QString key = QStringLiteral("align");
  const QList<QJsonObject> paragraphs = selectedParagraphs();
  const bool all = std::all_of(paragraphs.begin(), paragraphs.end(), [&key, &align](const QJsonObject& paragraph) {
    return paragraph.value(key).toString() == align;
  });
  changeParagraphs([&key, &align, all](QJsonObject& paragraph) {
    if (all) {
      paragraph.remove(key);
    } else {
      paragraph.insert(key, align);
    }
  });
}

void DraftTextEditor::setLineSpacing(double factor) {
  const QString key = QStringLiteral("spacing");
  changeParagraphs([&key, factor](QJsonObject& paragraph) {
    if (!(factor > 0.0)) {
      paragraph.remove(key);
      return;
    }
    QJsonObject spacing = paragraph.value(key).toObject();
    if (!spacing.contains(QStringLiteral("style"))) {
      spacing.insert(QStringLiteral("style"), QStringLiteral("at_least"));
    }
    spacing.insert(QStringLiteral("factor"), factor);
    paragraph.insert(key, spacing);
  });
}

DraftTextEditor::List DraftTextEditor::list() const {
  const QList<QTextBlock> blocks = selectedBlocks();
  if (blocks.isEmpty()) {
    return List::None;
  }
  const List first = listItem(blocks.constFirst()).list;
  const bool same = std::all_of(blocks.begin(), blocks.end(),
                                [first](const QTextBlock& block) { return listItem(block).list == first; });
  return same ? first : List::None;
}

void DraftTextEditor::setList(List list) {
  if (!m_open || !m_rich) {
    return;
  }
  const QList<QTextBlock> blocks = selectedBlocks();
  if (blocks.isEmpty()) {
    return;
  }
  const ListItem previous = listItem(blocks.constFirst().previous());
  int at = previous.list == list ? previous.at + 1 : 1;
  QTextCursor edit(document());
  edit.beginEditBlock();
  for (const QTextBlock& block : blocks) {
    const ListItem item = listItem(block);
    // An empty line between the selected ones gets no marker.
    if (item.list == List::None && (list == List::None || (blocks.size() > 1 && block.length() <= 1))) {
      continue;
    }
    // The marker takes the format of the letters after it.
    QJsonObject span;
    if (const auto letters = block.begin(); !letters.atEnd()) {
      span = parsed(letters.fragment().charFormat().property(SpanProperty));
    } else {
      span = parsed(textCursor().charFormat().property(SpanProperty));
    }
    span.remove(QStringLiteral("stack"));

    QJsonObject paragraph = parsed(block.blockFormat().property(ParagraphProperty));
    const double left = number(paragraph, "left");
    if (list == List::None) {
      // Its text back to where its marker was, without the marker's stop.
      setNumber(paragraph, "left", std::max(0.0, left + number(paragraph, "first")));
      setNumber(paragraph, "first", 0.0);
      QJsonArray stops;
      for (const QJsonValue& stop : paragraph.value(QStringLiteral("tabs")).toArray()) {
        if (number(stop.toObject(), "at") != left) {
          stops.append(stop);
        }
      }
      if (stops.isEmpty()) {
        paragraph.remove(QStringLiteral("tabs"));
      } else {
        paragraph.insert(QStringLiteral("tabs"), stops);
      }
    } else if (item.list == List::None) {
      const double text = left + ListIndent;
      setNumber(paragraph, "left", text);
      setNumber(paragraph, "first", -ListIndent);
      QJsonArray stops;
      stops.append(QJsonObject{{QStringLiteral("at"), text}, {QStringLiteral("kind"), QStringLiteral("left")}});
      for (const QJsonValue& stop : paragraph.value(QStringLiteral("tabs")).toArray()) {
        if (number(stop.toObject(), "at") > text) {
          stops.append(stop);
        }
      }
      paragraph.insert(QStringLiteral("tabs"), stops);
    }
    edit.setPosition(block.position());
    edit.setBlockFormat(blockFormat(paragraph));
    if (item.length > 0) {
      edit.setPosition(block.position() + item.length, QTextCursor::KeepAnchor);
      edit.removeSelectedText();
    }
    if (list != List::None) {
      edit.insertText(markerOf(list, at), spanFormat(span));
      ++at;
    }
  }
  edit.endEditBlock();
  emit formattingChanged();
}

bool DraftTextEditor::continueList() {
  QTextCursor caret = textCursor();
  const QTextBlock block = caret.block();
  const ListItem item = listItem(block);
  if (caret.hasSelection() || item.list == List::None || caret.positionInBlock() < item.length) {
    return false;
  }
  if (block.length() - 1 == item.length) {
    setList(List::None);
    return true;
  }
  QJsonObject paragraph = parsed(block.blockFormat().property(ParagraphProperty));
  paragraph.remove(QStringLiteral("column_break"));
  QJsonObject span = parsed(caret.charFormat().property(SpanProperty));
  span.remove(QStringLiteral("stack"));
  const QTextCharFormat format = spanFormat(span);
  caret.beginEditBlock();
  caret.insertBlock(blockFormat(paragraph), format);
  caret.insertText(markerOf(item.list, item.at + 1), format);
  caret.endEditBlock();
  setTextCursor(caret);
  ensureCursorVisible();
  return true;
}

void DraftTextEditor::insertLetters(const QString& letters) {
  if (!m_open) {
    return;
  }
  QTextCursor caret = textCursor();
  QJsonObject span = parsed(caret.charFormat().property(SpanProperty));
  // In a stack they are its part, right after it or in its place not.
  if (m_rich && span.contains(QStringLiteral("stack")) && (caret.hasSelection() || selectedPieces().isEmpty())) {
    span.remove(QStringLiteral("stack"));
    caret.insertText(letters, spanFormat(span));
  } else {
    caret.insertText(letters);
  }
  setTextCursor(caret);
}

bool DraftTextEditor::event(QEvent* event) {
  // The formatting keys are the text's, not a command's shortcut.
  if (event->type() == QEvent::ShortcutOverride && m_rich &&
      !formattingKey(*static_cast<QKeyEvent*>(event)).isEmpty()) {
    event->accept();
    return true;
  }
  return QTextEdit::event(event);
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
  if (m_rich) {
    if (const QString key = formattingKey(*event); !key.isEmpty()) {
      toggleSpan(key);
      event->accept();
      return;
    }
    if (enter && (event->modifiers() & ~Qt::KeypadModifier) == Qt::NoModifier && continueList()) {
      event->accept();
      return;
    }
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
  // window losing the focus does not, nor does a control of the toolbar.
  QWidget* now = QApplication::focusWidget();
  const bool toToolbar = m_toolbar != nullptr && now != nullptr && m_toolbar->isAncestorOf(now);
  if (event->reason() == Qt::MouseFocusReason && !toToolbar) {
    commit();
  }
}

} // namespace mitcad::drawings
