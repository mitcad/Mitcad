// SPDX-License-Identifier: MIT
#include "ChoiceList.hpp"

#include <utility>

#include <QAbstractItemView>
#include <QComboBox>
#include <QEvent>
#include <QObject>
#include <QPointer>
#include <QTimer>

namespace mitcad {
namespace {

// Waits for one closing of the list it belongs to.
class ClosingWatch : public QObject {
public:
  ClosingWatch(QAbstractItemView* list, QObject* context, std::function<void()> then)
      : QObject(list), m_context(context), m_then(std::move(then)) {
    list->installEventFilter(this);
  }

  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::Hide) {
      watched->removeEventFilter(this);
      if (!m_context.isNull()) {
        // The combo hides its list before it tells the choice.
        QTimer::singleShot(0, m_context.data(), std::move(m_then));
      }
      deleteLater();
    }
    return false;
  }

private:
  QPointer<QObject> m_context;
  std::function<void()> m_then;
};

} // namespace

void setListChoices(QComboBox* box, const QList<ListChoice>& choices) {
  QList<ListChoice> present;
  for (int i = 0; i < box->count(); ++i) {
    present.append({box->itemText(i), box->itemData(i).toString()});
  }
  if (present == choices) {
    return;
  }
  box->clear();
  for (const ListChoice& choice : choices) {
    box->addItem(choice.text, choice.id);
  }
}

bool listOpen(const QComboBox* box) { return box->view()->isVisible(); }

void whenListCloses(const QComboBox* box, QObject* context, std::function<void()> then) {
  new ClosingWatch(box->view(), context, std::move(then)); // the list's child
}

} // namespace mitcad
