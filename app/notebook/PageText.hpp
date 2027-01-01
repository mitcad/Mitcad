// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QByteArray>
#include <QHash>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QTextEdit>
#include <QTimer>
#include <QVector>

class QMimeData;

namespace mitcad {

class LinkOffer;

// A page of the Notebook in its editor (docs/user-guide "Notebook"): plain
// Markdown in a text field that reads as formatted text. The document holds
// the page's lines as the user sees them, so the cursor, the selection, Copy
// and Undo are those of any text field; only the line being edited shows its
// Markdown, the signs of the others are not drawn, and a to-do's box, a value,
// a picture and a rule are painted in their place. What is a sign and what is
// a word says the model (core/model/src/notebook/editor.rs, the
// `notebook_page` query's `editor`), read again after every change (`read`).

// A run of a line's words, and what the link or the value in it is now.
struct PageRun {
  int from = 0;
  int to = 0;
  bool bold = false;
  bool italic = false;
  bool code = false;
  bool embed = false;
  int link = -1;        // the page's link, from 0
  QString address;      // of [text](address)
  QString state;        // found, value, several, missing, broken
  QString value;        // shown in place
  QString kind;         // what the link is about
  QString name;         // the name in the text
  bool operator==(const PageRun& o) const {
    return from == o.from && to == o.to && bold == o.bold && italic == o.italic && code == o.code &&
           embed == o.embed && link == o.link && address == o.address && state == o.state && value == o.value &&
           kind == o.kind && name == o.name;
  }
};

// What is shown of a line.
struct PageLine {
  QString kind; // paragraph, heading, list_item, todo, table, code, note, rule, blank, properties
  int part = 0; // which line of its block
  int level = 0;
  int leadFrom = -1; // the sign of a list item or a to-do
  int leadTo = -1;
  bool numbered = false;
  QString note;
  QString status; // open, addressed, resolved
  int todo = 0;   // the to-do's number; 0 before it has one
  QString pin;    // none, pinned, lost, about
  QVector<QPair<int, int>> hide;
  QVector<PageRun> runs;
  QVector<QPair<int, int>> cells;
  QVector<double> pads; // after each cell, so that a table's columns line up
  bool operator==(const PageLine& o) const {
    return kind == o.kind && part == o.part && level == o.level && leadFrom == o.leadFrom && leadTo == o.leadTo &&
           numbered == o.numbered && note == o.note && status == o.status && todo == o.todo && pin == o.pin &&
           hide == o.hide && runs == o.runs && cells == o.cells && pads == o.pads;
  }
};

// A link of the page, in the order of the text.
struct PageLink {
  QString name;
  QString state;
  QString value;
  QString kind;
  QString label;
  bool embed = false;
  int line = 0;
  int column = 0; // of its name in the line
  QJsonObject target;
  QJsonArray candidates;
};

// The answer's `editor`.
struct PageShown {
  QString text;
  QVector<PageLine> lines; // none: not read (the model is busy)
  QVector<PageLink> links;
  bool todos = true;
};
PageShown pageShown(const QJsonObject& editor);

// What Enter at the end of `line` begins the next one with: the same list
// or checkbox, one deeper number; `ends` true when the item is empty, so
// that Enter ends the list instead.
QString nextLineSign(const QString& line, bool& ends);

class PageText : public QTextEdit {
  Q_OBJECT

public:
  explicit PageText(QWidget* parent = nullptr);

  // What the page would show with this text; asked after each change.
  std::function<PageShown(const QString& text)> read;
  // A picture of the design by its name; null when there is none.
  std::function<QImage(const QString& name)> picture;
  // The items `[[` and `@` offer: `link_items`' answer for these words.
  std::function<QJsonArray(const QString& words)> items;
  // A click on a link (not in the line being edited, there with Ctrl), on a
  // to-do's box, on its number or the mark in the margin.
  std::function<void(int link)> linkClicked;
  std::function<void(int line)> boxClicked;
  std::function<void(int line)> pinClicked;
  // Pictures' bytes and files dropped or pasted.
  std::function<void(const QByteArray& bytes, const QString& name)> pictureGiven;
  std::function<void(const QStringList& paths)> filesGiven;
  // The text changed; the keyboard left a line that has a to-do without a
  // number; the keyboard left the page.
  std::function<void()> edited;
  std::function<void()> todoLeft;
  std::function<void()> leftPage;

  // Shows a page: a new one with a fresh Undo, or with `keep` the same page
  // as the design has it now (after a save, the design's Undo or an agent's
  // edit), the cursor where it was; its own Undo stays when the text did.
  void setPage(const PageShown& page, bool keep);
  // The text as the user sees it, without markers.
  QString pageText() const;
  const PageShown& shown() const { return m_page; }
  // Reads the lines again now (they are read a moment after a change).
  void refresh();
  // The line with the cursor, from 0.
  int currentLine() const;
  void goToLine(int line);
  // Replaces line `line`.
  void replaceLine(int line, const QString& text);
  QString lineText(int line) const;

  // The toolbar's.
  void setHeading(int level); // 0: none
  void wrapSelection(const QString& sign);
  void setListSign(const QString& sign); // "- ", "1. ", "- [ ] "; again: none
  void insertTable();
  void insertAtCursor(const QString& text);
  void insertParagraph(const QString& text); // on lines of its own
  void startLink(); // types [[
  // Writes a link where the cursor is, in place of the name being written.
  void insertLink(const QString& name, const QJsonObject& target, bool embed = false);
  // The links written so since the page was saved that are still there, as
  // `edit_page` takes them: `name`, `target`, and the `line` and `column`
  // where each is now.
  QJsonArray chosenLinks() const;
  void clearChosen() { m_chosen.clear(); }

  // An agent's click or key changed the window: what is written until the
  // next save may be the agent's.
  void noteAgentChange();
  bool agentTouched() const { return m_agentTouched; }
  // Whether that was a moment ago: its keys may still be on their way.
  bool agentJustChanged() const { return m_agentHold.isActive(); }
  void clearAgentTouched() { m_agentTouched = agentJustChanged(); }

  QSize sizeHint() const override { return QSize(380, 480); }

protected:
  void paintEvent(QPaintEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  bool event(QEvent* event) override;
  void focusInEvent(QFocusEvent* event) override;
  void focusOutEvent(QFocusEvent* event) override;
  void changeEvent(QEvent* event) override;
  bool canInsertFromMimeData(const QMimeData* source) const override;
  void insertFromMimeData(const QMimeData* source) override;
  QMimeData* createMimeDataFromSelection() const override;

private:
  friend class PageFormats;
  friend class PageMargin;

  struct Hit {
    enum Kind { None, Box, Link } kind = None;
    int line = -1;
    int link = -1;
    bool operator==(const Hit& o) const { return kind == o.kind && line == o.line && link == o.link; }
  };

  // A link whose item was chosen; `place` keeps its name selected while the
  // text around it changes.
  struct ChosenLink {
    QTextCursor place;
    QString name;
    QJsonObject target;
  };

  void changed();
  void apply(const PageShown& page);
  void followCursor(bool force = false);
  void formatLine(int line);
  Hit hitAt(const QPoint& at) const;
  // Where characters of a line are in the viewport (their first row).
  QRectF rangeRect(const QTextBlock& block, int from, int to) const;
  QRectF lineRect(const QTextBlock& block) const;
  QRectF boxRect(const QTextBlock& block, const PageLine& line) const;
  void paintUnder(QPainter& painter);
  void paintOver(QPainter& painter);
  void alignTables(QVector<PageLine>& lines) const;
  QImage pictureNamed(const QString& name) const;
  QSizeF pictureSize(const QString& name) const;
  void offerLinks();
  void closeOffered();
  void placeMargin();
  void logPlaces();

  QVector<ChosenLink> m_chosen;
  PageShown m_page;
  QString m_text; // as last read
  class PageFormats* m_formats = nullptr;
  class PageMargin* m_margin = nullptr;
  LinkOffer* m_offered = nullptr;
  QTimer m_later;
  int m_active = -1; // the line being edited
  Hit m_pressed;
  // The keyboard came with Tab and did nothing here yet: Tab goes on to the
  // next control, also from a list's line, which it else pushes in.
  bool m_tabbedIn = false;
  bool m_setting = false;
  bool m_agentTouched = false;
  QTimer m_agentHold; // runs for a moment after an agent's click or key
  mutable QHash<QString, QImage> m_pictures;
  QString m_logged;
};

} // namespace mitcad
