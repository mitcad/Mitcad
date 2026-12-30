// SPDX-License-Identifier: MIT
// Buttons at the end of a command panel's title row (mitcad#564: Change
// Parameters, which opens the parameter table while the panel stays open),
// the feature's name field in that row (mitcad#6699),
// and sections of a command's own under the result (mitcad#648,
// mitcad#1010: Measure's actions and history), whose columns the panel's
// rows may line up with (mitcad#5567: an options form).
#include "CommandPanel.hpp"

#include <algorithm>
#include <functional>
#include <utility>

#include <QAction>
#include <QBoxLayout>
#include <QCheckBox>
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
#include <QStringList>
#include <QToolButton>
#include <QWidget>
#include <QtLogging>

#include "CheckRow.hpp"
#include "Command.hpp"
#include "CommandMessage.hpp"
#include "Diagnostics.hpp"
#include "FeatureNameField.hpp"
#include "GlassCard.hpp"
#include "TestSync.hpp"

namespace mitcad {
namespace {

// Logs where a title row button or the name field is, in the main window's
// coordinates as the panel's other places ("Panel Extrude parameters at
// x,y"), once it shows and whenever it or what it is in moves, when that
// changed.
class HeaderPlace : public QObject {
public:
  HeaderPlace(QWidget* button, QString line) : QObject(button), m_button(button), m_line(std::move(line)) {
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
    if (!uiPlacesLogged() || m_button == nullptr || !m_button->isVisible()) {
      return;
    }
    const QPoint at = GlassCard::mapToHost(m_button, m_button->rect().center());
    const QString line = QStringLiteral("%1 at %2,%3").arg(m_line).arg(at.x()).arg(at.y());
    if (line != m_logged) {
      m_logged = line;
      qDebug().noquote() << line;
    }
  }

  QPointer<QWidget> m_button;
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
  auto* button = new QToolButton(this);
  button->setDefaultAction(action);
  button->setToolButtonStyle(Qt::ToolButtonIconOnly);
  button->setAutoRaise(true);
  // The keyboard stays in the value fields, as with OK and Cancel.
  button->setFocusPolicy(Qt::NoFocus);
  // "command_solid.parameters": "parameters".
  addHeaderButton(button, action->objectName().section(QLatin1Char('.'), -1));
}

void CommandPanel::addHeaderStop(QToolButton* button, const QString& id) {
  if (button == nullptr || m_titleRow == nullptr) {
    return;
  }
  button->setParent(this);
  addHeaderButton(button, id);
  m_headerStops.emplace_back(button);
  // Tab from it goes on in the panel's order (stepFocus).
  button->installEventFilter(this);
}

void CommandPanel::addHeaderButton(QToolButton* button, const QString& id) {
  button->setObjectName(QStringLiteral("commandHeader_") + id);
  m_titleRow->addWidget(button);
  new HeaderPlace(button, QStringLiteral("Panel %1 %2").arg(m_def.name, id));
}

void CommandPanel::setFeatureName(const FeatureName& name) {
  if (m_titleRow == nullptr || (m_nameField == nullptr && !name.shown)) {
    return;
  }
  if (m_nameField == nullptr) {
    m_nameField = new FeatureNameField(FeatureNameField::Keys::Panel, this);
    m_nameField->setObjectName(QStringLiteral("commandFeatureName"));
    connect(m_nameField, &FeatureNameField::nameTyped, this, [this](const QString& text) {
      if (const auto call = CommandPresenter::actions().nameTyped) {
        call(text);
      }
    });
    m_nameField->installEventFilter(this); // Tab (stepFocus)
    m_namePlace = new TitleRowField(this, m_titleRow, m_titleColumn, m_title, 1, m_nameField);
    new HeaderPlace(m_nameField, QStringLiteral("Panel %1 name").arg(m_def.name));
  }
  m_nameField->showName(name);
  m_namePlace->place();
  if (const QString shown = name.shown ? name.name : QString(); !name.typed && shown != m_loggedName) {
    m_loggedName = shown;
    qDebug().noquote() << QStringLiteral("Panel %1 name: %2").arg(m_def.name, shown);
  }
}

void CommandPanel::logTitleRow() const {
  const QBoxLayout* header = m_titleRow;
  if (header == nullptr) {
    return;
  }
  const QString prefix = QStringLiteral("commandHeader_");
  QStringList ids;
  for (int i = 0; i < header->count(); ++i) {
    const QLayoutItem* item = header->itemAt(i);
    const QWidget* widget = item != nullptr ? item->widget() : nullptr;
    if (widget != nullptr && widget->objectName().startsWith(prefix)) {
      ids << widget->objectName().mid(prefix.size());
    }
  }
  qDebug().noquote() << QStringLiteral("Panel %1 title row: %2").arg(m_def.name, ids.join(QStringLiteral(", ")));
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

int CommandPanel::inputFieldsNeed() {
  int widest = 0;
  for (const auto& row : m_rows) {
    // The fields beside their labels in the panel's own form, as
    // inputControlsNeed's labels, of the rows shown now: the least width the
    // form keeps a field beside its label at (a layout's least width of a
    // widget: its minimum width where it has one, else its minimum size
    // hint, or its size hint where it does not shrink below it).
    if (row->form != m_form || row->label == nullptr || row->label == row->title || row->label->text().isEmpty() ||
        row->field == nullptr || row->field->isHidden()) {
      continue;
    }
    const QWidget* field = row->field;
    int least = 0;
    const auto* box = row->input->type == InputDef::Type::Check ? qobject_cast<const QCheckBox*>(row->check) : nullptr;
    if (box != nullptr) {
      // The box alone, also while it shows its label's text (mitcad#6893):
      // a need that grew with the text would keep the rows under their
      // labels where they have room beside them.
      least = checkBoxAloneWidth(*box);
    } else if (field->minimumWidth() > 0) {
      least = field->minimumWidth();
    } else if (field->sizePolicy().horizontalPolicy() != QSizePolicy::Ignored) {
      least = (field->sizePolicy().horizontalPolicy() & QSizePolicy::ShrinkFlag) != 0
                  ? field->minimumSizeHint().width()
                  : std::max(field->sizeHint().width(), field->minimumSizeHint().width());
    }
    widest = std::max(widest, least);
  }
  return widest;
}

void CommandPanel::sayInputNeeds() {
  if (m_columnsReference.isNull()) {
    return;
  }
  const int controls = inputControlsNeed();
  const int fields = inputFieldsNeed();
  if (controls != m_saidControlsNeed || fields != m_saidFieldsNeed) {
    m_saidControlsNeed = controls;
    m_saidFieldsNeed = fields;
    emit inputNeedsChanged();
  }
}

void CommandPanel::alignInputs(const QWidget* reference, int controlsStart, int controlsEnd, bool inLine) {
  m_columnsReference = reference;
  m_columnsStart = controlsStart;
  m_columnsEnd = controlsEnd;
  m_columnsInLine = inLine;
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
  // The section's controls' end known: the panel's fields end there; on
  // their lines from the section's controls' start while the section keeps
  // the panel's rows there, else under their labels, as the section's own
  // rows are (mitcad#5731: some of the panel's rows beside their labels at
  // a column no row of the section used, others under them).
  const bool wanted = reference != nullptr && m_columnsEnd > 0;
  const bool inLine = wanted && m_columnsInLine && m_columnsStart >= 0 && m_columnsEnd > m_columnsStart;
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
    const int end = host->mapFromGlobal(reference->mapToGlobal(QPoint(m_columnsEnd, 0))).x();
    if (inLine) {
      const int start = host->mapFromGlobal(reference->mapToGlobal(QPoint(m_columnsStart, 0))).x();
      label = std::max(0, start - area.left() - labelSpacing());
    }
    right = std::clamp(area.left() + area.width() - end, 0, area.width() / 2);
  }
  // Every row beside its label, or every row under it: never some of each
  // (the form wraps a long row on its own otherwise).
  const QFormLayout::RowWrapPolicy policy = wanted && !inLine ? QFormLayout::WrapAllRows : QFormLayout::WrapLongRows;
  if (m_form->rowWrapPolicy() != policy) {
    m_form->setRowWrapPolicy(policy);
  }
  // A check box never lacks room beside its label: with the rows under
  // their labels its row is one line, the label's text beside the box
  // (mitcad#6893: the box stood alone on the line under its label).
  const bool beside = policy == QFormLayout::WrapAllRows;
  for (const auto& row : m_rows) {
    auto* box = row->input->type == InputDef::Type::Check ? qobject_cast<QCheckBox*>(row->check) : nullptr;
    if (box == nullptr || row->form != m_form || row->label == nullptr || row->label == row->title) {
      continue;
    }
    if (setCheckTextBeside(*m_form, *row->label, *row->field, *box, beside)) {
      row->labelBeside = beside;
      // One that follows other inputs is the box's in both places (refreshRow).
      if (!beside && !row->input->tooltipFor) {
        box->setToolTip(row->input->tooltip);
      }
      scheduleLogLayout();
    }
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
  const QString line = inLine ? QStringLiteral("Panel %1 input columns from %2 to %3")
                                    .arg(m_def.name)
                                    .arg(area.left() + label + labelSpacing())
                                    .arg(area.left() + area.width() - right)
                       : wanted ? QStringLiteral("Panel %1 inputs under their labels, ending at %2")
                                      .arg(m_def.name)
                                      .arg(area.left() + area.width() - right)
                                : QStringLiteral("Panel %1 input columns of its own").arg(m_def.name);
  if (line != m_loggedColumns) {
    m_loggedColumns = line;
    qDebug().noquote() << line;
    scheduleLogLayout();
  }
  // The rows' needs as they are shown now (a row shown or hidden since).
  sayInputNeeds();
}

} // namespace mitcad
