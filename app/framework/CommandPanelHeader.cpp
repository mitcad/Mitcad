// SPDX-License-Identifier: MIT
// Buttons at the end of a command panel's title row (mitcad#564: Change
// Parameters, which opens the parameter table while the panel stays open),
// and sections of a command's own under the result (mitcad#648,
// mitcad#1010: Measure's actions and history), whose columns the panel's
// rows may line up with (mitcad#5567: an options form).
#include "CommandPanel.hpp"

#include <algorithm>
#include <functional>
#include <utility>

#include <QAction>
#include <QBoxLayout>
#include <QEvent>
#include <QFormLayout>
#include <QLabel>
#include <QLayout>
#include <QLayoutItem>
#include <QObject>
#include <QPoint>
#include <QPointer>
#include <QPushButton>
#include <QRect>
#include <QSizePolicy>
#include <QToolButton>
#include <QWidget>
#include <QtLogging>

#include "Command.hpp"
#include "CommandMessage.hpp"
#include "GlassCard.hpp"
#include "TestSync.hpp"

namespace mitcad {
namespace {

// Logs where a title row button is, in the main window's coordinates as the
// panel's other places ("Panel Extrude parameters at x,y"), once it shows
// and whenever it or what it is in moves, when that changed.
class HeaderButtonPlace : public QObject {
public:
  HeaderButtonPlace(QToolButton* button, QString line)
      : QObject(button), m_button(button), m_line(std::move(line)) {
    button->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    const QEvent::Type type = event->type();
    if (type == QEvent::Show && watched == m_button.data() && !m_watching) {
      // The rows it is in are there by now: their moves move it too.
      m_watching = true;
      for (QWidget* parent = m_button->parentWidget(); parent != nullptr; parent = parent->parentWidget()) {
        parent->installEventFilter(this);
      }
    }
    if (type == QEvent::Show || type == QEvent::Move || type == QEvent::Resize) {
      TestSync::singleShot(0, this, [this] { log(); });
    }
    return QObject::eventFilter(watched, event);
  }

private:
  void log() {
    if (m_button == nullptr || !m_button->isVisible()) {
      return;
    }
    const QPoint at = GlassCard::mapToHost(m_button, m_button->rect().center());
    const QString line = QStringLiteral("%1 at %2,%3").arg(m_line).arg(at.x()).arg(at.y());
    if (line != m_logged) {
      m_logged = line;
      qDebug().noquote() << line;
    }
  }

  QPointer<QToolButton> m_button;
  QString m_line;
  QString m_logged;
  bool m_watching = false;
};

} // namespace

void CommandPanel::addHeaderAction(QAction* action) {
  // The title row (the icon and the name), also where the pick prompt is
  // under it (mitcad#4943: the first row is then the title and the prompt).
  QBoxLayout* header = m_titleRow;
  if (action == nullptr || header == nullptr) {
    return;
  }
  // "command_solid.parameters": "parameters".
  const QString id = action->objectName().section(QLatin1Char('.'), -1);
  auto* button = new QToolButton(this);
  button->setObjectName(QStringLiteral("commandHeader_") + id);
  button->setDefaultAction(action);
  button->setToolButtonStyle(Qt::ToolButtonIconOnly);
  button->setAutoRaise(true);
  // The keyboard stays in the value fields, as with OK and Cancel.
  button->setFocusPolicy(Qt::NoFocus);
  header->addWidget(button);
  new HeaderButtonPlace(button, QStringLiteral("Panel %1 %2").arg(m_def.name, id));
}

void CommandPanel::addSection(QWidget* section, std::function<QStringList()> places) {
  auto* box = qobject_cast<QBoxLayout*>(layout());
  if (section == nullptr || box == nullptr) {
    return;
  }
  // Under the result and the message, above the buttons: the panel in the
  // order of the task, the picks, what they measure, what to do with it
  // (mitcad#1010); after the button beside the message (mitcad#1634).
  const int at = box->indexOf(m_messageAction);
  // As wide as the panel, with no minimum width of its own in its column:
  // its height is then the one for the panel's width, not for a wider
  // minimum, where its rows would be cut in height (mitcad#2956).
  section->setSizePolicy(QSizePolicy::Ignored, section->sizePolicy().verticalPolicy());
  box->insertWidget(at < 0 ? box->count() : at + 1, section);
  // Its moves move what it logs (mitcad#528), as the rows' do.
  section->installEventFilter(this);
  if (places) {
    m_sectionPlaces.push_back(std::move(places));
  }
  scheduleLogLayout();
}

int CommandPanel::labelSpacing() {
  // The style's spacing where it depends on the widgets (a negative
  // spacing): the parameter form's 8 px, so that the x the fields start at
  // is known (mitcad#5567).
  if (m_form->horizontalSpacing() < 0) {
    m_form->setHorizontalSpacing(8);
  }
  return m_form->horizontalSpacing();
}

int CommandPanel::inputControlsNeed() {
  int widest = 0;
  for (const auto& row : m_rows) {
    // A label beside its field in the panel's own form (not a title over
    // its field or a list).
    if (row->form == m_form && row->label != nullptr && row->label != row->title && !row->label->text().isEmpty()) {
      widest = std::max(widest, row->label->sizeHint().width());
    }
  }
  return widest > 0 ? widest + labelSpacing() : 0;
}

void CommandPanel::alignInputs(const QWidget* reference, int controlsStart, int controlsEnd) {
  m_columnsReference = reference;
  m_columnsStart = controlsStart;
  m_columnsEnd = controlsEnd;
  m_columnsTries = 0;
  if (!m_columnsQueued) {
    m_columnsQueued = true;
    // Once the panel's layout has placed its rows and the section.
    TestSync::singleShot(0, this, [this] {
      m_columnsQueued = false;
      applyInputColumns();
    });
  }
}

void CommandPanel::applyInputColumns() {
  QWidget* host = m_form->parentWidget();
  const QRect area = m_form->geometry();
  const QWidget* reference = m_columnsReference.data();
  const bool wanted = reference != nullptr && m_columnsStart >= 0 && m_columnsEnd > m_columnsStart;
  int label = 0;
  int right = 0;
  if (wanted) {
    if (host == nullptr || area.width() <= 0) {
      // No place yet: again as the event loop turns, a few times at most.
      if (++m_columnsTries <= 10 && !m_columnsQueued) {
        m_columnsQueued = true;
        TestSync::singleShot(0, this, [this] {
          m_columnsQueued = false;
          applyInputColumns();
        });
      }
      return;
    }
    const int start = host->mapFromGlobal(reference->mapToGlobal(QPoint(m_columnsStart, 0))).x();
    const int end = host->mapFromGlobal(reference->mapToGlobal(QPoint(m_columnsEnd, 0))).x();
    label = std::max(0, start - area.left() - labelSpacing());
    right = std::clamp(area.left() + area.width() - end, 0, area.width() / 2);
  }
  for (const auto& row : m_rows) {
    if (row->form == m_form && row->label != nullptr && row->label != row->title) {
      row->label->setMinimumWidth(label);
    }
  }
  int left = 0;
  int top = 0;
  int oldRight = 0;
  int bottom = 0;
  m_form->getContentsMargins(&left, &top, &oldRight, &bottom);
  if (oldRight != right) {
    m_form->setContentsMargins(left, top, right, bottom);
  }
  const QString line = wanted ? QStringLiteral("Panel %1 input columns from %2 to %3")
                                    .arg(m_def.name)
                                    .arg(area.left() + label + labelSpacing())
                                    .arg(area.left() + area.width() - right)
                              : QStringLiteral("Panel %1 input columns of its own").arg(m_def.name);
  if (line != m_loggedColumns) {
    m_loggedColumns = line;
    qDebug().noquote() << line;
    scheduleLogLayout();
  }
}

} // namespace mitcad
