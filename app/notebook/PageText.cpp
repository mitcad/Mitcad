// SPDX-License-Identifier: MIT
#include "PageText.hpp"

#include <algorithm>
#include <cmath>
#include <type_traits>
#include <utility>

#include <QAbstractTextDocumentLayout>
#include <QBuffer>
#include <QCoreApplication>
#include <QEvent>
#include <QFontDatabase>
#include <QFontInfo>
#include <QFontMetricsF>
#include <QGuiApplication>
#include <QKeyEvent>
#include <QMimeData>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QRegularExpression>
#include <QScrollBar>
#include <QSignalBlocker>
#include <QSyntaxHighlighter>
#include <QTextBlock>
#include <QTextBlockUserData>
#include <QTextCursor>
#include <QTextDocument>
#include <QTextDocumentFragment>
#include <QTextLayout>
#include <QUrl>
#include <QtLogging>

#include "../agent/PrivateMark.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "LinkOffer.hpp"

namespace mitcad {
namespace {

constexpr int kMarginWidth = 40;     // the margin with the to-dos' numbers and pins
constexpr int kPictureHeight = 320;  // the tallest a picture in a page is shown
constexpr double kColumnGap = 18.0;  // between a table's columns
constexpr int kAgentHoldMs = 1500;    // how long an agent's keys may still be on their way
constexpr double kHeadings[] = {1.6, 1.35, 1.2, 1.1, 1.0, 1.0};

QVector<QPair<int, int>> pairsOf(const QJsonValue& value) {
  QVector<QPair<int, int>> pairs;
  for (const QJsonValue& entry : value.toArray()) {
    const QJsonArray pair = entry.toArray();
    pairs.append({pair.at(0).toInt(), pair.at(1).toInt()});
  }
  return pairs;
}

// A line's data beside its text: it moves with the line while the text
// changes, so a line never takes the look of another.
class LineData : public QTextBlockUserData {
public:
  PageLine line;
};

const PageLine* lineOf(const QTextBlock& block) {
  const auto* data = static_cast<const LineData*>(block.userData());
  return data != nullptr ? &data->line : nullptr;
}

bool isPicture(const QString& name) {
  const QString lower = name.toLower();
  return lower.endsWith(QLatin1String(".png")) || lower.endsWith(QLatin1String(".jpg")) ||
         lower.endsWith(QLatin1String(".jpeg"));
}

// Whether the run is shown in place as something other than its words.
bool shownInPlace(const PageRun& run) {
  return run.embed && (!run.value.isEmpty() || isPicture(run.name) || isPicture(run.address));
}

QString pictureOf(const PageRun& run) {
  if (!run.embed || !run.value.isEmpty()) {
    return {};
  }
  return isPicture(run.name) ? run.name : isPicture(run.address) ? run.address : QString();
}

} // namespace

PageShown pageShown(const QJsonObject& editor) {
  PageShown page;
  page.text = editor.value(QStringLiteral("text")).toString();
  page.todos = editor.value(QStringLiteral("todos")).toBool();
  for (const QJsonValue& value : editor.value(QStringLiteral("links")).toArray()) {
    const QJsonObject from = value.toObject();
    PageLink link;
    link.name = from.value(QStringLiteral("name")).toString();
    link.state = from.value(QStringLiteral("state")).toString();
    link.value = from.value(QStringLiteral("value")).toString();
    link.kind = from.value(QStringLiteral("kind")).toString();
    link.label = from.value(QStringLiteral("label")).toString();
    link.embed = from.value(QStringLiteral("embed")).toBool();
    link.line = from.value(QStringLiteral("line")).toInt();
    link.column = from.value(QStringLiteral("column")).toInt();
    link.target = from.value(QStringLiteral("target")).toObject();
    link.candidates = from.value(QStringLiteral("candidates")).toArray();
    page.links.append(link);
  }
  for (const QJsonValue& value : editor.value(QStringLiteral("lines")).toArray()) {
    const QJsonObject from = value.toObject();
    PageLine line;
    line.kind = from.value(QStringLiteral("kind")).toString();
    line.part = from.value(QStringLiteral("part")).toInt();
    line.level = from.value(QStringLiteral("level")).toInt();
    line.numbered = from.value(QStringLiteral("numbered")).toBool();
    line.note = from.value(QStringLiteral("note")).toString();
    line.status = from.value(QStringLiteral("status")).toString();
    line.todo = from.value(QStringLiteral("todo")).toInt();
    line.pin = from.value(QStringLiteral("pin")).toString();
    if (const QJsonArray lead = from.value(QStringLiteral("lead")).toArray(); lead.size() == 2) {
      line.leadFrom = lead.at(0).toInt();
      line.leadTo = lead.at(1).toInt();
    }
    line.hide = pairsOf(from.value(QStringLiteral("hide")));
    line.cells = pairsOf(from.value(QStringLiteral("cells")));
    for (const QJsonValue& entry : from.value(QStringLiteral("runs")).toArray()) {
      const QJsonObject own = entry.toObject();
      PageRun run;
      run.from = own.value(QStringLiteral("from")).toInt();
      run.to = own.value(QStringLiteral("to")).toInt();
      run.bold = own.value(QStringLiteral("bold")).toBool();
      run.italic = own.value(QStringLiteral("italic")).toBool();
      run.code = own.value(QStringLiteral("code")).toBool();
      run.embed = own.value(QStringLiteral("embed")).toBool();
      run.link = own.value(QStringLiteral("link")).toInt(-1);
      run.address = own.value(QStringLiteral("address")).toString();
      if (run.link >= 0 && run.link < page.links.size()) {
        const PageLink& link = page.links.at(run.link);
        run.state = link.state;
        run.value = link.value;
        run.kind = link.kind;
        run.name = link.name;
      }
      line.runs.append(run);
    }
    page.lines.append(line);
  }
  return page;
}

// Writes `text` in place of `now`, which begins at `from`: only what differs
// between the same beginning and the same end, so that the cursor and a
// chosen link stay where they are.
static void replaceChanged(QTextDocument* document, int from, const QString& now, const QString& text) {
  qsizetype head = 0;
  while (head < now.size() && head < text.size() && now.at(head) == text.at(head)) {
    ++head;
  }
  qsizetype tail = 0;
  while (tail < now.size() - head && tail < text.size() - head &&
         now.at(now.size() - 1 - tail) == text.at(text.size() - 1 - tail)) {
    ++tail;
  }
  QTextCursor change(document);
  change.setPosition(from + static_cast<int>(head));
  change.setPosition(from + static_cast<int>(now.size() - tail), QTextCursor::KeepAnchor);
  change.insertText(text.mid(head, text.size() - head - tail));
}

QString nextLineSign(const QString& line, bool& ends) {
  static const QRegularExpression item(QStringLiteral(R"(^(\s*)(?:([-*+])|(\d{1,8})([.)])) (\[[ ?xX]\] ?)?(.*)$)"));
  ends = false;
  const QRegularExpressionMatch found = item.match(line);
  if (!found.hasMatch()) {
    return {};
  }
  ends = found.captured(6).trimmed().isEmpty();
  const QString sign = found.captured(2).isEmpty()
                           ? QString::number(found.captured(3).toInt() + 1) + found.captured(4)
                           : found.captured(2);
  return found.captured(1) + sign + QLatin1Char(' ') +
         (found.captured(5).isEmpty() ? QString() : QStringLiteral("[ ] "));
}

// The look of each line's characters.
class PageFormats : public QSyntaxHighlighter {
public:
  explicit PageFormats(PageText* text) : QSyntaxHighlighter(text->document()), m_text(*text) {}

protected:
  void highlightBlock(const QString& text) override {
    const PageLine* line = lineOf(currentBlock());
    if (line == nullptr || text.isEmpty()) {
      return;
    }
    const QPalette palette = m_text.palette();
    const QFont base = m_text.font();
    const double size = QFontInfo(base).pixelSize();
    const bool active = currentBlock().blockNumber() == m_text.m_active;
    const auto length = static_cast<int>(text.size());
    QVector<QTextCharFormat> look(length);
    const auto each = [&](int from, int to, const auto& change) {
      for (int i = std::max(0, from); i < std::min(to, length); ++i) {
        change(look[i]);
      }
    };
    const auto pixels = [](QTextCharFormat& format, double px) {
      format.setProperty(QTextFormat::FontPixelSize, std::max(1, static_cast<int>(std::lround(px))));
    };
    if (line->kind == QLatin1String("heading")) {
      const double scale = kHeadings[std::clamp(line->level, 1, 6) - 1];
      each(0, length, [&](QTextCharFormat& format) {
        pixels(format, size * scale);
        format.setFontWeight(QFont::Bold);
      });
    } else if (line->kind == QLatin1String("code")) {
      each(0, length, [&](QTextCharFormat& format) { mono(format); });
    } else if (line->kind == QLatin1String("properties")) {
      each(0, length, [&](QTextCharFormat& format) {
        format.setForeground(themeColor(ColorRole::TextSecondary, palette));
      });
    } else if (line->kind == QLatin1String("table") && line->part == 0) {
      each(0, length, [](QTextCharFormat& format) { format.setFontWeight(QFont::Bold); });
    }
    if (line->status == QLatin1String("resolved")) {
      each(line->leadTo, length, [&](QTextCharFormat& format) {
        format.setForeground(themeColor(ColorRole::TextSecondary, palette));
        format.setFontStrikeOut(!active);
      });
    }
    for (const PageRun& run : line->runs) {
      each(run.from, run.to, [&](QTextCharFormat& format) {
        if (run.bold) {
          format.setFontWeight(QFont::Bold);
        }
        if (run.italic) {
          format.setFontItalic(true);
        }
        if (run.code) {
          mono(format);
          format.setBackground(themeColor(ColorRole::HoverFill, palette));
        }
        if (run.link >= 0 || !run.address.isEmpty()) {
          link(format, run, palette);
        }
      });
    }
    if (active) {
      const QColor sign = themeColor(ColorRole::TextSecondary, palette);
      for (const QPair<int, int>& part : line->hide) {
        each(part.first, part.second, [&](QTextCharFormat& format) { format.setForeground(sign); });
      }
    } else {
      const bool wholeLine = line->kind == QLatin1String("rule");
      for (const QPair<int, int>& part : line->hide) {
        each(part.first, part.second, [&](QTextCharFormat& format) {
          format = QTextCharFormat();
          format.setForeground(QColor(Qt::transparent));
          if (!wholeLine) {
            pixels(format, 1);
          }
        });
      }
      // The sign keeps its room: a bullet or a box is painted there.
      if (line->leadFrom >= 0 && !line->numbered) {
        each(line->leadFrom, line->leadTo, [](QTextCharFormat& format) {
          format = QTextCharFormat();
          format.setForeground(QColor(Qt::transparent));
        });
      }
      for (const PageRun& run : line->runs) {
        if (shownInPlace(run) && run.from < length) {
          each(run.from, run.to, [&](QTextCharFormat& format) {
            format = QTextCharFormat();
            format.setForeground(QColor(Qt::transparent));
            pixels(format, 1);
          });
          // One character takes the room of what is painted.
          QTextCharFormat& room = look[run.from];
          room.setFontLetterSpacingType(QFont::AbsoluteSpacing);
          if (const QString picture = pictureOf(run); !picture.isEmpty()) {
            const QSizeF wanted = m_text.pictureSize(picture);
            QFont tall = base;
            tall.setPixelSize(100);
            const QFontMetricsF metrics(tall);
            const double px = wanted.height() / (metrics.height() / 100.0);
            pixels(room, px);
            const double own = metrics.horizontalAdvance(text.at(run.from)) * px / 100.0;
            room.setFontLetterSpacing(wanted.width() - own);
          } else {
            room.setProperty(QTextFormat::FontPixelSize, static_cast<int>(std::lround(size)));
            const QFontMetricsF metrics(base);
            room.setFontLetterSpacing(metrics.horizontalAdvance(run.value) + 2 -
                                      metrics.horizontalAdvance(text.at(run.from)));
          }
        }
      }
      // A table's columns: the first sign after a cell takes what the cell
      // leaves of its column.
      for (qsizetype i = 0; i < line->cells.size() && i < line->pads.size(); ++i) {
        if (const int at = line->cells.at(i).second; at < length) {
          look[at].setFontLetterSpacingType(QFont::AbsoluteSpacing);
          look[at].setFontLetterSpacing(line->pads.at(i));
        }
      }
    }
    for (int i = 0; i < length;) {
      int end = i + 1;
      while (end < length && look.at(end) == look.at(i)) {
        ++end;
      }
      setFormat(i, end - i, look.at(i));
      i = end;
    }
  }

private:
  static void mono(QTextCharFormat& format) {
    format.setFontFamilies({QFontDatabase::systemFont(QFontDatabase::FixedFont).family()});
    format.setFontFixedPitch(true);
  }

  static void link(QTextCharFormat& format, const PageRun& run, const QPalette& palette) {
    const bool sound = run.link < 0 || run.state == QLatin1String("found") || run.state == QLatin1String("value");
    format.setForeground(themeColor(sound ? ColorRole::AccentText : ColorRole::WarningText, palette));
    // The state is in the line under it too, not in the color alone.
    format.setUnderlineStyle(sound                                    ? QTextCharFormat::SingleUnderline
                             : run.state == QLatin1String("several")  ? QTextCharFormat::DashUnderline
                             : run.state == QLatin1String("missing")  ? QTextCharFormat::DotLine
                                                                      : QTextCharFormat::WaveUnderline);
    format.setUnderlineColor(format.foreground().color());
    if (run.state == QLatin1String("broken")) {
      format.setFontStrikeOut(true);
    }
  }

  PageText& m_text;
};

// The margin at the page's left: each to-do's number and its pin.
class PageMargin : public QWidget {
public:
  explicit PageMargin(PageText* text) : QWidget(text), m_text(*text) {
    setObjectName(QStringLiteral("pageMargin"));
    setCursor(Qt::PointingHandCursor);
  }

protected:
  void paintEvent(QPaintEvent* /*event*/) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    QFont small = m_text.font();
    small.setPixelSize(std::max(9, QFontInfo(small).pixelSize() - 2));
    painter.setFont(small);
    const QColor ink = themeColor(ColorRole::TextSecondary, m_text.palette());
    each([&](const PageLine& line, const QRectF& row) {
      const double height = QFontMetricsF(m_text.font()).height();
      const QRectF first(0, row.top(), width(), std::min(row.height(), height));
      const QPointF center(8, first.center().y());
      QPainterPath pin;
      pin.moveTo(center + QPointF(0, 6));
      pin.lineTo(center + QPointF(-3.6, -0.5));
      pin.arcTo(QRectF(center + QPointF(-4.2, -6), QSizeF(8.4, 8.4)), 215, -250);
      pin.closeSubpath();
      const bool lost = line.pin == QLatin1String("lost");
      const QColor color = lost ? themeColor(ColorRole::WarningText, m_text.palette()) : ink;
      if (line.pin != QLatin1String("about")) {
        painter.setPen(QPen(color, 1, line.pin == QLatin1String("pinned") || lost ? Qt::SolidLine : Qt::DotLine));
        painter.setBrush(line.pin == QLatin1String("pinned") ? QBrush(color) : Qt::NoBrush);
        painter.drawPath(pin);
        if (lost) {
          painter.drawLine(center + QPointF(-4, 5), center + QPointF(4, -6));
        }
      }
      if (line.todo > 0) {
        painter.setPen(ink);
        painter.drawText(first.adjusted(16, 0, -2, 0), Qt::AlignVCenter | Qt::AlignRight, QString::number(line.todo));
      }
      return true;
    });
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    each([&](const PageLine& /*line*/, const QRectF& row, int number) {
      if (event->button() == Qt::LeftButton && row.contains(QPointF(row.center().x(), event->position().y())) &&
          m_text.pinClicked) {
        m_text.pinClicked(number);
        return false;
      }
      return true;
    });
  }

  bool event(QEvent* event) override {
    if (event->type() == QEvent::ToolTip) {
      setToolTip(m_text.isReadOnly() ? QString()
                                     : QCoreApplication::translate("mitcad::PageText", "Pins the to-do to a place in the view, or moves its pin"));
    }
    return QWidget::event(event);
  }

private:
  template <class Call>
  void each(const Call& call) {
    for (QTextBlock block = m_text.cursorForPosition(QPoint(0, 0)).block(); block.isValid(); block = block.next()) {
      const QRectF row = m_text.lineRect(block);
      if (row.top() > height()) {
        break;
      }
      const PageLine* line = lineOf(block);
      if (line == nullptr || line->kind != QLatin1String("todo") || line->part != 0 || !m_text.m_page.todos) {
        continue;
      }
      bool on = true;
      if constexpr (std::is_invocable_v<Call, const PageLine&, const QRectF&, int>) {
        on = call(*line, row, block.blockNumber());
      } else {
        on = call(*line, row);
      }
      if (!on) {
        break;
      }
    }
  }

  PageText& m_text;
};

PageText::PageText(QWidget* parent) : QTextEdit(parent) {
  setObjectName(QStringLiteral("pageText"));
  setAcceptRichText(false);
  setLineWrapMode(QTextEdit::WidgetWidth);
  setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
  setTabChangesFocus(false);
  document()->setDocumentMargin(8);
  viewport()->setMouseTracking(true);
  // A page's words are in no picture an agent gets: it reads the pieces the
  // user approved with the notebook_page query.
  agent::markPrivateFromAgents(this);
  m_formats = new PageFormats(this);
  m_margin = new PageMargin(this);
  m_later.setSingleShot(true);
  connect(&m_later, &QTimer::timeout, this, [this] { refresh(); });
  // Not watched by TestSync: only what waits for the user's own press minds it.
  m_agentHold.setSingleShot(true);
  m_agentHold.setInterval(kAgentHoldMs);
  connect(&m_agentHold, &QTimer::timeout, this,
          [] { qDebug().noquote() << QStringLiteral("Page: no agent used the window for a moment"); });
  connect(this, &QTextEdit::textChanged, this, [this] { changed(); });
  connect(this, &QTextEdit::cursorPositionChanged, this, [this] { followCursor(); });
  connect(verticalScrollBar(), &QScrollBar::valueChanged, m_margin, [this] {
    m_margin->update();
    closeOffered();
  });
  connect(document()->documentLayout(), &QAbstractTextDocumentLayout::update, m_margin, [this] { m_margin->update(); });
  placeMargin();
}

QString PageText::pageText() const { return toPlainText(); }

void PageText::setPage(const PageShown& page, bool keep) {
  m_setting = true;
  m_pictures.clear();
  if (!keep) {
    m_active = -1;
    m_chosen.clear();
    setPlainText(page.text);
    moveCursor(QTextCursor::Start);
  } else if (page.text != toPlainText()) {
    // What differs between the same beginning and the same end, so that the
    // cursor and the scroll stay.
    replaceChanged(document(), 0, toPlainText(), page.text);
    // Undone in the design, not here.
    document()->clearUndoRedoStacks();
  }
  m_setting = false;
  m_text = toPlainText();
  apply(page);
  followCursor(true);
}

void PageText::changed() {
  if (m_setting) {
    return;
  }
  m_later.start(0);
}

void PageText::refresh() {
  m_later.stop();
  if (m_page.lines.isEmpty()) {
    return; // no page is open: an empty answer would be asked for again and again
  }
  const QString now = toPlainText();
  if (now == m_text) {
    return; // only the look changed
  }
  m_tabbedIn = false; // written, also by an input method or the toolbar
  if (read) {
    PageShown page = read(now);
    if (page.lines.isEmpty()) {
      m_later.start(200); // the model is a job's: again in a moment
    } else {
      m_text = now;
      apply(page);
    }
  }
  offerLinks();
  if (edited) {
    edited();
  }
}

void PageText::apply(const PageShown& page) {
  m_page = page;
  alignTables(m_page.lines);
  QTextBlock block = document()->begin();
  for (qsizetype i = 0; i < m_page.lines.size() && block.isValid(); ++i, block = block.next()) {
    auto* data = static_cast<LineData*>(block.userData());
    const bool fresh = data == nullptr;
    if (fresh) {
      data = new LineData;
      block.setUserData(data);
    }
    if (fresh || !(data->line == m_page.lines.at(i))) {
      data->line = m_page.lines.at(i);
      m_formats->rehighlightBlock(block);
    }
  }
  viewport()->update();
  m_margin->update();
  TestSync::singleShot(0, this, [this] { logPlaces(); });
}

void PageText::alignTables(QVector<PageLine>& lines) const {
  const QFontMetricsF plain(font());
  QFont strong = font();
  strong.setBold(true);
  const QFontMetricsF bold(strong);
  // A cell's words as they are shown.
  const auto width = [&](const PageLine& line, const QString& text, const QPair<int, int>& cell) {
    double sum = 0;
    for (int at = cell.first; at < cell.second && at < text.size(); ++at) {
      const bool hidden = std::any_of(line.hide.begin(), line.hide.end(), [at](const QPair<int, int>& part) {
        return at >= part.first && at < part.second;
      });
      const PageRun* placed = nullptr;
      for (const PageRun& run : line.runs) {
        if (shownInPlace(run) && at >= run.from && at < run.to) {
          placed = &run;
        }
      }
      if (placed != nullptr) {
        sum += at == placed->from ? (placed->value.isEmpty() ? pictureSize(pictureOf(*placed)).width()
                                                             : plain.horizontalAdvance(placed->value) + 2)
                                  : 0;
      } else if (!hidden) {
        sum += (line.part == 0 ? bold : plain).horizontalAdvance(text.at(at));
      }
    }
    return sum;
  };
  for (qsizetype first = 0; first < lines.size(); ++first) {
    if (lines.at(first).kind != QLatin1String("table") || lines.at(first).part != 0) {
      continue;
    }
    qsizetype end = first + 1;
    while (end < lines.size() && lines.at(end).kind == QLatin1String("table") && lines.at(end).part != 0) {
      ++end;
    }
    QVector<QVector<double>> widths;
    QVector<double> columns;
    for (qsizetype i = first; i < end; ++i) {
      const QString text = document()->findBlockByNumber(static_cast<int>(i)).text();
      QVector<double> own;
      for (qsizetype c = 0; c < lines.at(i).cells.size(); ++c) {
        own.append(width(lines.at(i), text, lines.at(i).cells.at(c)));
        if (columns.size() <= c) {
          columns.append(0);
        }
        columns[c] = std::max(columns.at(c), own.last());
      }
      widths.append(own);
    }
    for (qsizetype i = first; i < end; ++i) {
      QVector<double> pads;
      for (qsizetype c = 0; c < widths.at(i - first).size(); ++c) {
        pads.append(columns.at(c) - widths.at(i - first).at(c) + kColumnGap);
      }
      lines[i].pads = pads;
    }
    first = end - 1;
  }
}

void PageText::formatLine(int line) {
  const QTextBlock block = document()->findBlockByNumber(line);
  if (block.isValid()) {
    m_formats->rehighlightBlock(block);
  }
}

void PageText::followCursor(bool force) {
  // Not under a press: the line would move away from the pointer.
  if (m_setting || (QGuiApplication::mouseButtons() & Qt::LeftButton && !force)) {
    return;
  }
  const int now = hasFocus() && !isReadOnly() ? textCursor().blockNumber() : -1;
  if (now == m_active) {
    if (now >= 0) {
      offerLinks();
    }
    return;
  }
  const int was = std::exchange(m_active, now);
  if (was >= 0) {
    formatLine(was);
  }
  if (now >= 0) {
    formatLine(now);
  }
  closeOffered();
  viewport()->update();
  m_margin->update();
  if (was >= 0) {
    refresh();
    const PageLine* line = lineOf(document()->findBlockByNumber(was));
    if (line != nullptr && line->kind == QLatin1String("todo") && line->todo == 0 && m_page.todos && todoLeft &&
        line->leadTo < document()->findBlockByNumber(was).length() - 1) {
      todoLeft();
    }
  }
}

int PageText::currentLine() const { return textCursor().blockNumber(); }

void PageText::goToLine(int line) {
  const QTextBlock block = document()->findBlockByNumber(line);
  if (!block.isValid()) {
    return;
  }
  QTextCursor cursor(block);
  if (isReadOnly()) {
    cursor.movePosition(QTextCursor::EndOfBlock, QTextCursor::KeepAnchor);
  } else {
    cursor.movePosition(QTextCursor::EndOfBlock);
  }
  setTextCursor(cursor);
  ensureCursorVisible();
}

QString PageText::lineText(int line) const { return document()->findBlockByNumber(line).text(); }

void PageText::replaceLine(int line, const QString& text) {
  const QTextBlock block = document()->findBlockByNumber(line);
  if (!block.isValid() || block.text() == text) {
    return;
  }
  replaceChanged(document(), block.position(), block.text(), text);
  refresh();
}

void PageText::setHeading(int level) {
  static const QRegularExpression sign(QStringLiteral("^#{1,6}\\s+"));
  QString text = lineText(currentLine());
  text.remove(sign);
  replaceLine(currentLine(), level > 0 ? QString(level, QLatin1Char('#')) + QLatin1Char(' ') + text : text);
  setFocus();
}

void PageText::wrapSelection(const QString& sign) {
  QTextCursor cursor = textCursor();
  if (!cursor.hasSelection()) {
    cursor.select(QTextCursor::WordUnderCursor);
  }
  const QString words = cursor.selectedText();
  if (words.contains(QChar::ParagraphSeparator)) {
    return; // a sign holds within one line
  }
  const bool on = words.size() > 2 * sign.size() && words.startsWith(sign) && words.endsWith(sign);
  const int start = cursor.selectionStart();
  const QString now = on ? words.mid(sign.size(), words.size() - 2 * sign.size()) : sign + words + sign;
  const auto length = static_cast<int>(sign.size());
  const int end = start + static_cast<int>(words.size());
  QTextCursor change(document());
  change.beginEditBlock();
  for (const int at : {on ? end - length : end, start}) {
    change.setPosition(at);
    if (on) {
      change.setPosition(at + length, QTextCursor::KeepAnchor);
      change.removeSelectedText();
    } else {
      change.insertText(sign);
    }
  }
  change.endEditBlock();
  if (words.isEmpty()) {
    cursor.setPosition(start + static_cast<int>(sign.size()));
  } else {
    cursor.setPosition(start);
    cursor.setPosition(start + static_cast<int>(now.size()), QTextCursor::KeepAnchor);
  }
  setTextCursor(cursor);
  setFocus();
}

void PageText::setListSign(const QString& sign) {
  static const QRegularExpression item(QStringLiteral(R"(^(\s*)(?:[-*+]|\d{1,8}[.)]) (?:\[[ ?xX]\] ?)?)"));
  QTextCursor cursor = textCursor();
  const int first = document()->findBlock(cursor.selectionStart()).blockNumber();
  const int last = document()->findBlock(cursor.selectionEnd()).blockNumber();
  cursor.beginEditBlock();
  int number = 1;
  for (int i = first; i <= last; ++i) {
    const QTextBlock block = document()->findBlockByNumber(i);
    const QString text = block.text();
    if (text.trimmed().isEmpty() && first != last) {
      continue;
    }
    const QRegularExpressionMatch found = item.match(text);
    const QString indent = found.hasMatch() ? found.captured(1) : QString();
    const QString words = found.hasMatch() ? text.mid(found.capturedLength()) : text;
    const QString own = sign.startsWith(QLatin1Char('1')) ? QString::number(number++) + QStringLiteral(". ") : sign;
    const bool same = found.hasMatch() && found.captured() == indent + own;
    QTextCursor change(block);
    change.movePosition(QTextCursor::NextCharacter, QTextCursor::KeepAnchor,
                        static_cast<int>(text.size() - words.size()));
    change.insertText(same ? indent : indent + own);
  }
  cursor.endEditBlock();
  setFocus();
}

void PageText::insertAtCursor(const QString& text) {
  textCursor().insertText(text);
  setFocus();
}

void PageText::insertParagraph(const QString& text) {
  QTextCursor cursor = textCursor();
  cursor.beginEditBlock();
  cursor.movePosition(QTextCursor::EndOfBlock);
  if (!cursor.block().text().isEmpty()) {
    cursor.insertText(QStringLiteral("\n"));
  }
  cursor.insertText(text + QLatin1Char('\n'));
  cursor.endEditBlock();
  setTextCursor(cursor);
  setFocus();
}

void PageText::insertTable() {
  insertParagraph(tr("| Name | Value |") + QStringLiteral("\n|---|---|\n|  |  |"));
}

void PageText::startLink() {
  insertAtCursor(QStringLiteral("[["));
  refresh();
}

void PageText::insertLink(const QString& name, const QJsonObject& target, bool embed) {
  QTextCursor cursor = textCursor();
  const QString before = cursor.block().text().left(cursor.positionInBlock());
  QString words;
  const int start = linkBeingWritten(before, words);
  if (start >= 0) {
    embed = embed || (start > 0 && before.at(start - 1) == QLatin1Char('!') && before.at(start) == QLatin1Char('['));
    const int from = embed && start > 0 && before.at(start - 1) == QLatin1Char('!') ? start - 1 : start;
    cursor.movePosition(QTextCursor::PreviousCharacter, QTextCursor::KeepAnchor,
                        static_cast<int>(before.size()) - from);
  }
  cursor.insertText((embed ? QStringLiteral("![[") : QStringLiteral("[[")) + name + QStringLiteral("]]"));
  setTextCursor(cursor);
  closeOffered();
  if (!target.isEmpty()) {
    QTextCursor place(document());
    const int end = cursor.position() - 2;
    place.setPosition(end - static_cast<int>(name.size()));
    place.setPosition(end, QTextCursor::KeepAnchor);
    m_chosen.append({place, name, target});
  }
  refresh();
  setFocus();
}

QJsonArray PageText::chosenLinks() const {
  QJsonArray links;
  if (m_chosen.isEmpty()) {
    return links;
  }
  const QString text = toPlainText();
  for (const ChosenLink& link : m_chosen) {
    const int start = link.place.selectionStart();
    const int end = link.place.selectionEnd();
    const bool there = start >= 2 && link.place.selectedText() == link.name &&
                       text.mid(start - 2, 2) == QLatin1String("[[") &&
                       (text.mid(end, 2) == QLatin1String("]]") || text.mid(end, 1) == QLatin1String("|"));
    if (!there) {
      continue; // deleted, or written on: another name now
    }
    links.append(QJsonObject{{QStringLiteral("name"), link.name},
                             {QStringLiteral("target"), link.target},
                             {QStringLiteral("line"), static_cast<int>(text.left(start).count(QLatin1Char('\n')))},
                             {QStringLiteral("column"), static_cast<int>(start - 1 - text.lastIndexOf(QLatin1Char('\n'), start - 1))}});
  }
  return links;
}

// ---------------------------------------------------------------------------
// The list that [[ and @ open

void PageText::offerLinks() {
  if (isReadOnly() || !hasFocus() || !items) {
    return;
  }
  const QTextCursor cursor = textCursor();
  const QString before = cursor.block().text().left(cursor.positionInBlock());
  QString words;
  if (cursor.hasSelection() || linkBeingWritten(before, words) < 0) {
    closeOffered();
    return;
  }
  if (m_offered == nullptr) {
    m_offered = new LinkOffer(this);
    m_offered->setObjectName(QStringLiteral("pageLinkList"));
    m_offered->taken = [this](const QJsonObject& item) {
      insertLink(item.value(QStringLiteral("link")).toString(), item.value(QStringLiteral("target")).toObject());
    };
  }
  const QRect at = cursorRect();
  m_offered->offer(items(words), QRect(viewport()->mapToParent(at.topLeft()), at.size()));
}

void PageText::closeOffered() {
  if (m_offered != nullptr) {
    m_offered->hide();
  }
}

// ---------------------------------------------------------------------------
// Keys and the mouse

bool PageText::event(QEvent* event) {
  if (event->type() == QEvent::ShortcutOverride) {
    // The list's keys and every key that writes are the page's.
    auto* key = static_cast<QKeyEvent*>(event);
    const int code = key->key();
    if (m_offered != nullptr && m_offered->takes(key)) {
      event->accept();
      return true;
    }
    const auto held = key->modifiers() & ~(Qt::ShiftModifier | Qt::KeypadModifier);
    if (!isReadOnly() && held == Qt::NoModifier && (code == Qt::Key_Return || code == Qt::Key_Enter || code == Qt::Key_Tab ||
                                                    code == Qt::Key_Backtab)) {
      event->accept();
      return true;
    }
  }
  return QTextEdit::event(event);
}

void PageText::keyPressEvent(QKeyEvent* event) {
  const bool plain = (event->modifiers() & ~Qt::KeypadModifier) == Qt::NoModifier;
  const bool enter = event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter;
  const int pressed = event->key();
  if (m_tabbedIn && ((pressed == Qt::Key_Tab && plain) || pressed == Qt::Key_Backtab)) {
    closeOffered();
    QWidget::focusNextPrevChild(pressed == Qt::Key_Tab); // on its way to another control
    return;
  }
  if (pressed != Qt::Key_Shift && pressed != Qt::Key_Control && pressed != Qt::Key_Alt && pressed != Qt::Key_Meta) {
    m_tabbedIn = false;
  }
  if (m_offered != nullptr && m_offered->pressed(event)) {
    return;
  }
  if (isReadOnly()) {
    QTextEdit::keyPressEvent(event);
    return;
  }
  QTextCursor cursor = textCursor();
  if (enter && plain && !cursor.hasSelection()) {
    const PageLine* line = lineOf(cursor.block());
    const bool code = line != nullptr && line->kind == QLatin1String("code");
    bool ends = false;
    const QString sign = code ? QString() : nextLineSign(cursor.block().text(), ends);
    if (!sign.isEmpty() && cursor.positionInBlock() >= sign.trimmed().size()) {
      cursor.beginEditBlock();
      if (ends) {
        cursor.movePosition(QTextCursor::StartOfBlock);
        cursor.movePosition(QTextCursor::EndOfBlock, QTextCursor::KeepAnchor);
        cursor.removeSelectedText();
      } else {
        cursor.insertText(QLatin1Char('\n') + sign);
      }
      cursor.endEditBlock();
      setTextCursor(cursor);
      return;
    }
    cursor.insertText(QStringLiteral("\n"));
    setTextCursor(cursor);
    ensureCursorVisible();
    return;
  }
  if ((event->key() == Qt::Key_Tab && plain) || event->key() == Qt::Key_Backtab) {
    bool ends = false;
    if (nextLineSign(cursor.block().text(), ends).isEmpty()) {
      // No list: Tab goes on to the next control, as in the other panels.
      QWidget::focusNextPrevChild(event->key() == Qt::Key_Tab);
      return;
    }
    QTextCursor change(cursor.block());
    if (event->key() == Qt::Key_Tab) {
      change.insertText(QStringLiteral("  "));
    } else {
      const QString text = cursor.block().text();
      int spaces = 0;
      while (spaces < 2 && spaces < text.size() && text.at(spaces) == QLatin1Char(' ')) {
        ++spaces;
      }
      change.movePosition(QTextCursor::NextCharacter, QTextCursor::KeepAnchor, spaces);
      change.removeSelectedText();
    }
    return;
  }
  QTextEdit::keyPressEvent(event);
}

QRectF PageText::lineRect(const QTextBlock& block) const {
  return document()->documentLayout()->blockBoundingRect(block).translated(-horizontalScrollBar()->value(),
                                                                          -verticalScrollBar()->value());
}

QRectF PageText::rangeRect(const QTextBlock& block, int from, int to) const {
  const QTextLayout* layout = block.layout();
  const QTextLine line = layout->lineForTextPosition(from);
  if (!line.isValid()) {
    return {};
  }
  const QPointF origin = lineRect(block).topLeft();
  const double left = line.cursorToX(from);
  const int end = std::min(to, line.textStart() + line.textLength());
  const double right = line.cursorToX(end);
  return QRectF(origin + QPointF(left, line.y()), QSizeF(std::max(1.0, right - left), line.height()));
}

QRectF PageText::boxRect(const QTextBlock& block, const PageLine& line) const {
  const QRectF room = rangeRect(block, line.leadFrom, line.leadTo);
  const double side = std::min(room.width(), QFontMetricsF(font()).ascent());
  return QRectF(room.left() + 1, room.center().y() - side / 2, side, side);
}

PageText::Hit PageText::hitAt(const QPoint& at) const {
  const QTextBlock block = cursorForPosition(at).block();
  const PageLine* line = lineOf(block);
  if (line == nullptr || block.blockNumber() == m_active) {
    return {};
  }
  if (line->kind == QLatin1String("todo") && line->part == 0 && m_page.todos &&
      boxRect(block, *line).adjusted(-3, -3, 3, 3).contains(at)) {
    return {Hit::Box, block.blockNumber(), -1};
  }
  for (const PageRun& run : line->runs) {
    if (run.link < 0) {
      continue;
    }
    // A link over several rows: each part of it in its row.
    const QTextLayout* layout = block.layout();
    for (int from = run.from; from < run.to;) {
      const QTextLine row = layout->lineForTextPosition(from);
      if (!row.isValid()) {
        break;
      }
      if (rangeRect(block, from, run.to).contains(at)) {
        return {Hit::Link, block.blockNumber(), run.link};
      }
      from = std::max(from + 1, row.textStart() + row.textLength());
    }
  }
  return {};
}

void PageText::mousePressEvent(QMouseEvent* event) {
  m_pressed = {};
  m_tabbedIn = false;
  if (event->button() == Qt::LeftButton) {
    m_pressed = hitAt(event->position().toPoint());
    if (m_pressed.kind != Hit::None) {
      event->accept();
      return; // a click on it, not a place to write
    }
  }
  QTextEdit::mousePressEvent(event);
}

void PageText::mouseMoveEvent(QMouseEvent* event) {
  if (m_pressed.kind != Hit::None) {
    return;
  }
  if (event->buttons() == Qt::NoButton) {
    const Hit over = hitAt(event->position().toPoint());
    viewport()->setCursor(over.kind != Hit::None ? Qt::PointingHandCursor : Qt::IBeamCursor);
    QString tip;
    if (over.kind == Hit::Link && over.link < m_page.links.size()) {
      const PageLink& link = m_page.links.at(over.link);
      tip = link.state == QLatin1String("several")  ? tr("Several items have this name: click to choose")
            : link.state == QLatin1String("missing") ? tr("Nothing in the design has this name")
            : link.state == QLatin1String("broken")  ? tr("What this was about is no longer in the design")
                                                     : link.label;
    }
    viewport()->setToolTip(tip);
  }
  QTextEdit::mouseMoveEvent(event);
}

void PageText::mouseReleaseEvent(QMouseEvent* event) {
  if (m_pressed.kind != Hit::None) {
    const Hit pressed = std::exchange(m_pressed, {});
    if (hitAt(event->position().toPoint()) == pressed) {
      if (pressed.kind == Hit::Box && boxClicked) {
        boxClicked(pressed.line);
      } else if (pressed.kind == Hit::Link && linkClicked) {
        linkClicked(pressed.link);
      }
    }
    return;
  }
  QTextEdit::mouseReleaseEvent(event);
  // In the line being edited a link follows with Ctrl held.
  if (event->button() == Qt::LeftButton && event->modifiers().testFlag(Qt::ControlModifier) && linkClicked) {
    const QTextCursor cursor = cursorForPosition(event->position().toPoint());
    if (const PageLine* line = lineOf(cursor.block())) {
      for (const PageRun& run : line->runs) {
        if (run.link >= 0 && cursor.positionInBlock() >= run.from && cursor.positionInBlock() <= run.to) {
          linkClicked(run.link);
          return;
        }
      }
    }
  }
  TestSync::singleShot(0, this, [this] { followCursor(); });
}

void PageText::focusInEvent(QFocusEvent* event) {
  const Qt::FocusReason reason = event->reason();
  if (reason != Qt::PopupFocusReason && reason != Qt::ActiveWindowFocusReason) { // else it was here before
    m_tabbedIn = reason == Qt::TabFocusReason || reason == Qt::BacktabFocusReason;
  }
  QTextEdit::focusInEvent(event);
  followCursor();
}

void PageText::focusOutEvent(QFocusEvent* event) {
  QTextEdit::focusOutEvent(event);
  // A menu over the page or another application in front: still writing.
  if (event->reason() == Qt::PopupFocusReason || event->reason() == Qt::ActiveWindowFocusReason) {
    return;
  }
  closeOffered();
  followCursor(true);
  if (leftPage) {
    leftPage();
  }
}

void PageText::noteAgentChange() {
  m_agentTouched = true;
  if (!m_agentHold.isActive()) {
    // For UI tests, with the line at its end.
    qDebug().noquote() << QStringLiteral("Page: an agent used the window");
  }
  m_agentHold.start();
}

void PageText::changeEvent(QEvent* event) {
  QTextEdit::changeEvent(event);
  if ((event->type() == QEvent::PaletteChange || event->type() == QEvent::FontChange) && m_formats != nullptr) {
    alignTables(m_page.lines);
    m_formats->rehighlight();
    placeMargin();
  }
}

bool PageText::canInsertFromMimeData(const QMimeData* source) const {
  return !isReadOnly() && (source->hasImage() || source->hasUrls() || source->hasText());
}

void PageText::insertFromMimeData(const QMimeData* source) {
  if (isReadOnly()) {
    return;
  }
  QStringList paths;
  for (const QUrl& url : source->urls()) {
    if (url.isLocalFile()) {
      paths << url.toLocalFile();
    }
  }
  if (!paths.isEmpty() && filesGiven) {
    filesGiven(paths);
    return;
  }
  if (source->hasImage() && !source->hasText() && pictureGiven) {
    for (const auto& [format, name] : {std::pair("image/png", "picture.png"), std::pair("image/jpeg", "picture.jpg")}) {
      if (const QByteArray bytes = source->data(QLatin1String(format)); !bytes.isEmpty()) {
        pictureGiven(bytes, QLatin1String(name));
        return;
      }
    }
    const QImage image = qvariant_cast<QImage>(source->imageData());
    if (!image.isNull()) {
      QByteArray bytes;
      QBuffer buffer(&bytes);
      buffer.open(QIODevice::WriteOnly);
      if (image.save(&buffer, "PNG")) {
        pictureGiven(bytes, QStringLiteral("picture.png"));
      }
    }
    return;
  }
  QString text = source->text();
  text.replace(QStringLiteral("\r\n"), QStringLiteral("\n")).replace(QLatin1Char('\r'), QLatin1Char('\n'));
  textCursor().insertText(text);
  ensureCursorVisible();
}

QMimeData* PageText::createMimeDataFromSelection() const {
  auto* data = new QMimeData;
  data->setText(textCursor().selection().toPlainText());
  return data;
}

// ---------------------------------------------------------------------------
// What is painted in the signs' place

QImage PageText::pictureNamed(const QString& name) const {
  const auto known = m_pictures.constFind(name);
  if (known != m_pictures.cend()) {
    return known.value();
  }
  const QImage image = picture ? picture(name) : QImage();
  m_pictures.insert(name, image);
  return image;
}

QSizeF PageText::pictureSize(const QString& name) const {
  const QImage image = pictureNamed(name);
  const double room = std::max(80, viewport()->width() - 28);
  if (image.isNull()) {
    return QSizeF(std::min(room, 160.0), 32);
  }
  QSizeF size = image.deviceIndependentSize();
  const QSizeF most(room, kPictureHeight);
  return size.width() > most.width() || size.height() > most.height() ? size.scaled(most, Qt::KeepAspectRatio) : size;
}

void PageText::paintUnder(QPainter& painter) {
  const QPalette palette = this->palette();
  for (QTextBlock block = cursorForPosition(QPoint(0, 0)).block(); block.isValid(); block = block.next()) {
    const QRectF row = lineRect(block);
    if (row.top() > viewport()->height()) {
      break;
    }
    const PageLine* line = lineOf(block);
    if (line == nullptr) {
      continue;
    }
    const QRectF band(4, row.top(), viewport()->width() - 8, row.height());
    if (line->kind == QLatin1String("code")) {
      painter.fillRect(band, themeColor(ColorRole::HoverFill, palette));
    } else if (line->kind == QLatin1String("note")) {
      const bool warns = line->note == QLatin1String("warning") || line->note == QLatin1String("caution");
      painter.fillRect(band, themeColor(ColorRole::HoverFill, palette));
      painter.fillRect(QRectF(4, row.top(), 3, row.height()),
                       themeColor(warns ? ColorRole::WarningBadge : ColorRole::InfoBadge, palette));
    }
  }
}

void PageText::paintOver(QPainter& painter) {
  const QPalette palette = this->palette();
  const QColor ink = palette.color(QPalette::Text);
  const QColor rule = themeColor(ColorRole::Line, palette);
  painter.setRenderHint(QPainter::Antialiasing);
  for (QTextBlock block = cursorForPosition(QPoint(0, 0)).block(); block.isValid(); block = block.next()) {
    const QRectF row = lineRect(block);
    if (row.top() > viewport()->height()) {
      break;
    }
    const PageLine* line = lineOf(block);
    if (line == nullptr || block.blockNumber() == m_active) {
      continue;
    }
    if (line->kind == QLatin1String("rule")) {
      painter.setPen(QPen(rule, 1));
      painter.drawLine(QPointF(8, row.center().y()), QPointF(viewport()->width() - 8, row.center().y()));
    } else if (line->kind == QLatin1String("table")) {
      painter.setPen(QPen(rule, line->part == 0 ? 1.5 : 1));
      painter.drawLine(QPointF(8, row.bottom()), QPointF(viewport()->width() - 8, row.bottom()));
    } else if (line->kind == QLatin1String("list_item") && !line->numbered && line->leadFrom >= 0) {
      const QRectF room = rangeRect(block, line->leadFrom, line->leadTo);
      painter.setPen(Qt::NoPen);
      painter.setBrush(ink);
      painter.drawEllipse(QPointF(room.center().x() - 1, room.center().y() + 1), 2.2, 2.2);
    } else if (line->kind == QLatin1String("todo") && line->part == 0 && line->leadFrom >= 0) {
      const QRectF box = boxRect(block, *line);
      const bool check = line->status == QLatin1String("addressed");
      const bool done = line->status == QLatin1String("resolved");
      const QColor color = check ? themeColor(ColorRole::AccentText, palette)
                                 : themeColor(ColorRole::TextSecondary, palette);
      painter.setPen(QPen(color, 1.2));
      painter.setBrush(Qt::NoBrush);
      painter.drawRoundedRect(box, 2.5, 2.5);
      if (done) {
        painter.setPen(QPen(ink, 1.8, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        painter.drawPolyline(QPolygonF({box.topLeft() + QPointF(box.width() * 0.22, box.height() * 0.52),
                                        box.topLeft() + QPointF(box.width() * 0.42, box.height() * 0.74),
                                        box.topLeft() + QPointF(box.width() * 0.8, box.height() * 0.26)}));
      } else if (check) {
        QFont mark = font();
        mark.setBold(true);
        mark.setPixelSize(std::max(8, static_cast<int>(box.height() * 0.8)));
        painter.setFont(mark);
        painter.drawText(box, Qt::AlignCenter, QStringLiteral("?"));
      }
    }
    for (const PageRun& run : line->runs) {
      if (!shownInPlace(run)) {
        continue;
      }
      const QRectF room = rangeRect(block, run.from, run.from + 1);
      if (const QString name = pictureOf(run); !name.isEmpty()) {
        const QSizeF size = pictureSize(name);
        const QRectF at(QPointF(room.left(), room.center().y() - size.height() / 2), size);
        const QImage image = pictureNamed(name);
        if (image.isNull()) {
          painter.setPen(QPen(rule, 1, Qt::DashLine));
          painter.setBrush(Qt::NoBrush);
          painter.drawRect(at);
          painter.setPen(themeColor(ColorRole::TextSecondary, palette));
          painter.setFont(font());
          painter.drawText(at.adjusted(6, 0, -6, 0), Qt::AlignVCenter, tr("Picture not in the design"));
        } else {
          painter.setRenderHint(QPainter::SmoothPixmapTransform);
          painter.drawImage(at, image);
        }
      } else {
        QFont own = font();
        own.setBold(run.bold);
        painter.setFont(own);
        painter.setPen(ink);
        painter.drawText(QRectF(room.left(), room.top(), QFontMetricsF(own).horizontalAdvance(run.value) + 4, room.height()),
                         Qt::AlignVCenter | Qt::TextSingleLine, run.value);
      }
    }
  }
}

void PageText::paintEvent(QPaintEvent* event) {
  {
    QPainter under(viewport());
    paintUnder(under);
  }
  QTextEdit::paintEvent(event);
  QPainter over(viewport());
  paintOver(over);
}

void PageText::placeMargin() {
  setViewportMargins(kMarginWidth, 0, 0, 0);
  const QRect inside = contentsRect();
  m_margin->setGeometry(QRect(inside.left(), inside.top(), kMarginWidth, inside.height()));
}

void PageText::resizeEvent(QResizeEvent* event) {
  QTextEdit::resizeEvent(event);
  placeMargin();
  closeOffered();
  // A picture is as wide as the page has room for.
  for (QTextBlock block = document()->begin(); block.isValid(); block = block.next()) {
    if (const PageLine* line = lineOf(block)) {
      if (std::any_of(line->runs.begin(), line->runs.end(),
                      [](const PageRun& run) { return !pictureOf(run).isEmpty(); })) {
        m_formats->rehighlightBlock(block);
      }
    }
  }
}

void PageText::logPlaces() {
  if (!uiPlacesLogged() || !isVisible()) {
    return;
  }
  // For UI tests: where the to-dos' boxes and pins and the links are in the
  // window, with what each is, never the page's words.
  QStringList lines;
  const auto place = [this](const QPointF& at) {
    const QPoint in = viewport()->mapTo(window(), at.toPoint());
    return QStringLiteral("%1,%2").arg(in.x()).arg(in.y());
  };
  for (QTextBlock block = cursorForPosition(QPoint(0, 0)).block(); block.isValid(); block = block.next()) {
    const QRectF row = lineRect(block);
    if (row.top() > viewport()->height()) {
      break;
    }
    const PageLine* line = lineOf(block);
    if (line == nullptr) {
      continue;
    }
    const int number = block.blockNumber() + 1;
    lines << QStringLiteral("Page line %1 at %2").arg(number).arg(place(QPointF(row.right() - 12, row.center().y())));
    if (line->kind == QLatin1String("todo") && line->part == 0) {
      lines << QStringLiteral("Page to-do %1 at line %2: %3, pin %4, box at %5, margin at %6")
                   .arg(line->todo > 0 ? QString::number(line->todo) : QStringLiteral("new"))
                   .arg(number)
                   .arg(line->status, line->pin.isEmpty() ? QStringLiteral("none") : line->pin,
                        place(boxRect(block, *line).center()), place(QPointF(8 - kMarginWidth, row.center().y())));
    }
    for (const PageRun& run : line->runs) {
      if (run.link >= 0) {
        lines << QStringLiteral("Page link %1 at %2: %3%4")
                     .arg(run.link + 1)
                     .arg(place(rangeRect(block, run.from, shownInPlace(run) ? run.from + 1 : run.to).center()))
                     .arg(run.state, run.value.isEmpty() ? QString() : QStringLiteral(", value ") + logname::text(run.value));
      }
    }
  }
  const QString now = lines.join(QLatin1Char('\n'));
  if (now != m_logged) {
    m_logged = now;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

} // namespace mitcad
