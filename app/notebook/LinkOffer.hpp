// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QJsonArray>
#include <QJsonObject>
#include <QListWidget>
#include <QString>

class QKeyEvent;

namespace mitcad {

// Links to the design's items written as words (mitcad#8137): the list a text
// field offers after `[[` or `@`, shared by the Notebook's page (PageText) and
// the chat's message (agent/ChatPanel), and what a message links to.

// Where the link being written begins in `before`, the line up to the
// cursor: at its `[[`, or an `@` at the start of a word; -1 when none is.
// `name` gets what is written of it.
int linkBeingWritten(const QString& before, QString& name);

// The items (`link_items`' entries) a message links to, each once in its
// order: every `[[name]]`, and after an `@` at the start of a word the longest
// run of words that is an item's name. `items` gives those a name fits; only
// one named exactly so is taken, and two of the name are not guessed between.
QJsonArray linkedItems(const QString& text, const std::function<QJsonArray(const QString& words)>& items);
// What an assistant is told of them with the message; empty for none.
QString linkedContext(const QJsonArray& items);

// The list itself, over the field that `parent` holds; it never takes the
// keyboard: the field gives it its keys.
class LinkOffer : public QListWidget {
  Q_OBJECT

public:
  explicit LinkOffer(QWidget* parent);

  // An item was chosen, by a click, Enter or Tab.
  std::function<void(const QJsonObject& item)> taken;

  // Shows these items beside the cursor, `cursor` its place in the parent;
  // none: hidden.
  void offer(const QJsonArray& items, const QRect& cursor);
  // Whether an open list takes this key, and what it does there.
  bool takes(const QKeyEvent* key) const;
  bool pressed(const QKeyEvent* key);

private:
  void take();

  QJsonArray m_items;
};

} // namespace mitcad
