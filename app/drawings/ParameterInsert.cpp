// SPDX-License-Identifier: MIT
#include "ParameterInsert.hpp"

#include <exception>
#include <memory>
#include <utility>

#include <QAction>
#include <QDialog>
#include <QDialogButtonBox>
#include <QEvent>
#include <QHeaderView>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QObject>
#include <QPlainTextEdit>
#include <QPointer>
#include <QPushButton>
#include <QTextCursor>
#include <QTimer>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/PanelTree.hpp"
#include "../mcp/LogNames.hpp"
#include "ParameterReferences.hpp"

namespace mitcad::drawings {
namespace {

// The field's name in the log: its object name, else its class's.
QString fieldName(const QWidget* field) {
  return field->objectName().isEmpty() ? QString::fromLatin1(field->metaObject()->className()) : field->objectName();
}

// The design's parameters; none when the model cannot be asked.
QJsonArray parametersOf(const ParameterList& parameters) {
  if (!parameters) {
    return QJsonArray();
  }
  try {
    return parameters();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Insert Parameter: the parameters could not be read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    return QJsonArray();
  }
}

// Up and Down in the filter move through the list, as in a search field
// over a list.
class ListKeys : public QObject {
public:
  ListKeys(QLineEdit* filter, QTreeWidget* list) : QObject(filter), m_list(list) { filter->installEventFilter(this); }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() != QEvent::KeyPress) {
      return QObject::eventFilter(watched, event);
    }
    const int key = static_cast<QKeyEvent*>(event)->key();
    if (key != Qt::Key_Up && key != Qt::Key_Down) {
      return false;
    }
    QTreeWidgetItem* current = m_list->currentItem();
    QTreeWidgetItem* next = current == nullptr ? nullptr
                            : key == Qt::Key_Down ? m_list->itemBelow(current)
                                                  : m_list->itemAbove(current);
    if (current == nullptr) {
      for (int i = 0; i < m_list->topLevelItemCount(); ++i) {
        if (!m_list->topLevelItem(i)->isHidden()) {
          next = m_list->topLevelItem(i);
          break;
        }
      }
    }
    if (next != nullptr) {
      m_list->setCurrentItem(next);
    }
    return true;
  }

private:
  QTreeWidget* m_list;
};

// The menu's own entry, opened after the menu has closed.
QAction* addInsertAction(QMenu* menu, bool enabled) {
  menu->addSeparator();
  QAction* insert = menu->addAction(QObject::tr("&Insert Parameter…"));
  insert->setObjectName(QStringLiteral("insertParameter"));
  insert->setEnabled(enabled);
  return insert;
}

} // namespace

QList<PropertyEntry> titleBlockPropertyEntries(const QStringList& own) {
  // In the order of titleBlockNames() (the model's TITLE_NAMES), each
  // saying what it shows and what it falls back to, as the user guide's
  // table does.
  const QList<PropertyEntry> builtIn{
      {QStringLiteral("title"), QObject::tr("The sheet's title, else the property Title, else the design's name")},
      {QStringLiteral("name"), QObject::tr("The design's or the component's name")},
      {QStringLiteral("drawing"), QObject::tr("The drawing's name")},
      {QStringLiteral("number"), QObject::tr("The sheet's drawing number, else the part number")},
      {QStringLiteral("part_number"), QObject::tr("The property Part number")},
      {QStringLiteral("part_name"), QObject::tr("The name of the component the sheet's views show, else empty")},
      {QStringLiteral("sheet_part_number"),
       QObject::tr("The Part number of the component the sheet's views show, else empty")},
      {QStringLiteral("description"), QObject::tr("The property Description, else the design's comments")},
      {QStringLiteral("author"), QObject::tr("The sheet's Drawn By, else the property Author")},
      {QStringLiteral("date"), QObject::tr("The sheet's date, else today's")},
      {QStringLiteral("scale"), QObject::tr("The sheet's scale")},
      {QStringLiteral("sheet"), QObject::tr("The sheet and the number of sheets, such as 1/2")},
      {QStringLiteral("sheet_number"), QObject::tr("The sheet's number")},
      {QStringLiteral("sheets"), QObject::tr("The number of sheets")},
      {QStringLiteral("size"), QObject::tr("The sheet's size")},
      {QStringLiteral("units"), QObject::tr("The unit of the sheet's dimensions")},
      {QStringLiteral("projection"), QObject::tr("The projection method")},
      {QStringLiteral("revision"), QObject::tr("The latest revision's letter")},
      {QStringLiteral("release"), QObject::tr("The release of the version history the design is")},
      {QStringLiteral("material"), QObject::tr("The property Material, else the bodies' materials")},
      {QStringLiteral("mass"), QObject::tr("The property Mass, else the bodies' mass")}};
  // A template's own property goes before the name filled in by itself
  // (mitcad#8131): listed once, as its own.
  QList<PropertyEntry> out;
  for (const PropertyEntry& entry : builtIn) {
    if (!own.contains(entry.name, Qt::CaseInsensitive)) {
      out.append(entry);
    }
  }
  for (const QString& name : own) {
    if (!name.trimmed().isEmpty()) {
      out.append({name.trimmed(), QObject::tr("The template's own property, filled in per sheet")});
    }
  }
  return out;
}

QList<PropertyEntry> notePropertyEntries(const QStringList& own) {
  // The component's values worked out (the model's COMPUTED_KEYS of a
  // component) and its standing rows, as the user guide's "Properties in
  // texts" lists them; then the names a title block's field fills in and
  // the template's own properties (mitcad#5145), which a note shows as
  // the field does.
  QList<PropertyEntry> out{
      {QStringLiteral("Mass"), QObject::tr("The mass, with the components below it")},
      {QStringLiteral("Volume"), QObject::tr("The volume, with the components below it")},
      {QStringLiteral("Area"), QObject::tr("The surface area, with the components below it")},
      {QStringLiteral("Thickness"), QObject::tr("A sheet metal component's thickness")},
      {QStringLiteral("Length"), QObject::tr("A library or BUILD part's length")},
      {QStringLiteral("Kind"), QObject::tr("What kind of component it is")},
      {QStringLiteral("File name"), QObject::tr("The design's file name, a linked component's its file's")},
      {QStringLiteral("Part number"), QObject::tr("The property Part number")},
      {QStringLiteral("Description"), QObject::tr("The property Description")}};
  out.append(titleBlockPropertyEntries(own));
  return out;
}

std::optional<QString> askProperty(QWidget* parent, const QList<PropertyEntry>& properties) {
  QDialog dialog(parent);
  dialog.setWindowTitle(QObject::tr("Insert Property"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* filter = new QLineEdit(&dialog);
  filter->setObjectName(QStringLiteral("insertPropertyFilter"));
  filter->setPlaceholderText(QObject::tr("Filter by name"));
  filter->setClearButtonEnabled(true);
  layout->addWidget(filter);
  auto* list = new QTreeWidget(&dialog);
  list->setObjectName(QStringLiteral("insertPropertyList"));
  list->setRootIsDecorated(false);
  // Rows without children (docs/ui-conventions.md, lists and trees).
  panel::setCompactIndentation(list, panel::Indent::Flat);
  list->setColumnCount(2);
  list->setHeaderLabels({QObject::tr("Name"), QObject::tr("Shows")});
  list->header()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
  list->setMinimumWidth(420);
  for (const PropertyEntry& entry : properties) {
    auto* item = new QTreeWidgetItem(list, {entry.name, entry.shows});
    item->setData(0, Qt::UserRole, entry.name);
    item->setToolTip(1, entry.shows);
  }
  layout->addWidget(list);
  auto* other = new QLabel(QObject::tr("Any other name in braces shows the component's property of that name."),
                           &dialog);
  other->setWordWrap(true);
  layout->addWidget(other);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, &dialog);
  layout->addWidget(buttons);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setText(QObject::tr("Insert"));
  ok->setDefault(true);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  QObject::connect(list, &QTreeWidget::itemDoubleClicked, &dialog, &QDialog::accept);
  const auto update = [list, ok] { ok->setEnabled(list->currentItem() != nullptr && !list->currentItem()->isHidden()); };
  QObject::connect(list, &QTreeWidget::currentItemChanged, &dialog, update);
  QObject::connect(filter, &QLineEdit::textChanged, &dialog, [list, update](const QString& typed) {
    QTreeWidgetItem* first = nullptr;
    for (int i = 0; i < list->topLevelItemCount(); ++i) {
      QTreeWidgetItem* item = list->topLevelItem(i);
      const bool shown = item->text(0).contains(typed.trimmed(), Qt::CaseInsensitive);
      item->setHidden(!shown);
      if (shown && first == nullptr) {
        first = item;
      }
    }
    list->setCurrentItem(first);
    update();
  });
  new ListKeys(filter, list);
  if (list->topLevelItemCount() > 0) {
    list->setCurrentItem(list->topLevelItem(0));
  }
  update();
  filter->setFocus();
  qDebug().noquote() << QStringLiteral("Insert Property dialog opened: %1 names").arg(properties.size());
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted || list->currentItem() == nullptr ||
      list->currentItem()->isHidden()) {
    return std::nullopt;
  }
  const QString name = list->currentItem()->data(0, Qt::UserRole).toString();
  qDebug().noquote() << QStringLiteral("Insert Property dialog: %1").arg(name);
  return name;
}

std::optional<QString> askParameter(QWidget* parent, const QJsonArray& parameters) {
  const QList<ParameterEntry> entries = parameterEntries(parameters);
  QDialog dialog(parent);
  dialog.setWindowTitle(QObject::tr("Insert Parameter"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* filter = new QLineEdit(&dialog);
  filter->setObjectName(QStringLiteral("insertParameterFilter"));
  filter->setPlaceholderText(QObject::tr("Filter by name"));
  filter->setClearButtonEnabled(true);
  layout->addWidget(filter);
  auto* list = new QTreeWidget(&dialog);
  list->setObjectName(QStringLiteral("insertParameterList"));
  list->setRootIsDecorated(false);
  // Rows without children (docs/ui-conventions.md, lists and trees).
  panel::setCompactIndentation(list, panel::Indent::Flat);
  list->setColumnCount(2);
  list->setHeaderLabels({QObject::tr("Name"), QObject::tr("Value")});
  list->header()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
  list->setMinimumWidth(320);
  for (const ParameterEntry& entry : entries) {
    auto* item = new QTreeWidgetItem(list, {entry.name, entry.value});
    item->setData(0, Qt::UserRole, entry.name);
    item->setToolTip(0, entry.user ? QObject::tr("User parameter") : QObject::tr("Model parameter"));
  }
  layout->addWidget(list);
  auto* none = new QLabel(QObject::tr("This design has no parameters. Add them in Edit Parameters."), &dialog);
  none->setWordWrap(true);
  none->setVisible(entries.isEmpty());
  layout->addWidget(none);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, &dialog);
  layout->addWidget(buttons);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setText(QObject::tr("Insert"));
  ok->setDefault(true);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  QObject::connect(list, &QTreeWidget::itemDoubleClicked, &dialog, &QDialog::accept);
  const auto update = [list, ok] { ok->setEnabled(list->currentItem() != nullptr && !list->currentItem()->isHidden()); };
  QObject::connect(list, &QTreeWidget::currentItemChanged, &dialog, update);
  // The filter keeps the names that contain what is typed, the first of
  // them current.
  QObject::connect(filter, &QLineEdit::textChanged, &dialog, [list, update](const QString& typed) {
    QTreeWidgetItem* first = nullptr;
    for (int i = 0; i < list->topLevelItemCount(); ++i) {
      QTreeWidgetItem* item = list->topLevelItem(i);
      const bool shown = item->text(0).contains(typed.trimmed(), Qt::CaseInsensitive);
      item->setHidden(!shown);
      if (shown && first == nullptr) {
        first = item;
      }
    }
    list->setCurrentItem(first);
    update();
  });
  new ListKeys(filter, list);
  if (list->topLevelItemCount() > 0) {
    list->setCurrentItem(list->topLevelItem(0));
  }
  update();
  filter->setFocus();
  qDebug().noquote() << QStringLiteral("Insert Parameter dialog opened: %1 parameters").arg(entries.size());
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted || list->currentItem() == nullptr ||
      list->currentItem()->isHidden()) {
    return std::nullopt;
  }
  const QString name = list->currentItem()->data(0, Qt::UserRole).toString();
  qDebug().noquote() << QStringLiteral("Insert Parameter dialog: %1").arg(name);
  return name;
}

void addInsertParameter(QLineEdit* edit, ParameterList parameters, std::function<void()> inserted,
                        PropertyList properties) {
  edit->setContextMenuPolicy(Qt::CustomContextMenu);
  QObject::connect(
      edit, &QWidget::customContextMenuRequested, edit,
      [edit, parameters = std::move(parameters), inserted = std::move(inserted),
       properties = std::move(properties)](const QPoint& at) {
        const std::unique_ptr<QMenu> menu(edit->createStandardContextMenu());
        const bool editable = edit->isEnabled() && !edit->isReadOnly();
        QAction* insert = addInsertAction(menu.get(), editable);
        // Insert Property… beside it (mitcad#4505).
        QAction* property = nullptr;
        if (properties) {
          property = menu->addAction(QObject::tr("Insert Pr&operty…"));
          property->setObjectName(QStringLiteral("insertProperty"));
          property->setEnabled(editable);
        }
        qDebug().noquote() << QStringLiteral("Insert Parameter menu: %1").arg(fieldName(edit));
        const QPointer<QLineEdit> alive(edit);
        QAction* chosen = execMenu(menu.get(), edit->mapToGlobal(at));
        if (alive && chosen != nullptr && chosen == property) {
          QTimer::singleShot(0, edit, [edit, properties, inserted] {
            const QPointer<QLineEdit> field(edit);
            const std::optional<QString> name = askProperty(edit->window(), properties());
            if (!field || !name) {
              return;
            }
            const QString reference = QLatin1Char('{') + *name + QLatin1Char('}');
            edit->setFocus(Qt::OtherFocusReason);
            edit->insert(reference);
            qDebug().noquote() << QStringLiteral("Property inserted in %1: %2").arg(fieldName(edit), reference);
            if (inserted) {
              inserted();
            }
          });
          return;
        }
        if (!alive || chosen == nullptr || chosen != insert) {
          return;
        }
        QTimer::singleShot(0, edit, [edit, parameters, inserted] {
          const QPointer<QLineEdit> field(edit);
          const std::optional<QString> name = askParameter(edit->window(), parametersOf(parameters));
          if (!field || !name) {
            return;
          }
          const QString reference = parameterReference(*name);
          edit->setFocus(Qt::OtherFocusReason);
          edit->insert(reference);
          qDebug().noquote() << QStringLiteral("Parameter inserted in %1: %2").arg(fieldName(edit), reference);
          if (inserted) {
            inserted();
          }
        });
      });
}

void addInsertParameter(QPlainTextEdit* edit, ParameterList parameters, PropertyList properties) {
  edit->setContextMenuPolicy(Qt::CustomContextMenu);
  QObject::connect(
      edit, &QWidget::customContextMenuRequested, edit,
      [edit, parameters = std::move(parameters), properties = std::move(properties)](const QPoint& at) {
        const std::unique_ptr<QMenu> menu(edit->createStandardContextMenu());
        const bool editable = edit->isEnabled() && !edit->isReadOnly();
        QAction* insert = addInsertAction(menu.get(), editable);
        // Insert Property… beside it (a note's, mitcad#5049).
        QAction* property = nullptr;
        if (properties) {
          property = menu->addAction(QObject::tr("Insert Pr&operty…"));
          property->setObjectName(QStringLiteral("insertProperty"));
          property->setEnabled(editable);
        }
        qDebug().noquote() << QStringLiteral("Insert Parameter menu: %1").arg(fieldName(edit));
        const QPointer<QPlainTextEdit> alive(edit);
        // A scroll area's menu position is its viewport's.
        QAction* chosen = execMenu(menu.get(), edit->viewport()->mapToGlobal(at));
        if (alive && chosen != nullptr && chosen == property) {
          QTimer::singleShot(0, edit, [edit, properties] {
            const QPointer<QPlainTextEdit> field(edit);
            const std::optional<QString> name = askProperty(edit->window(), properties());
            if (!field || !name) {
              return;
            }
            const QString reference = QLatin1Char('{') + *name + QLatin1Char('}');
            edit->setFocus(Qt::OtherFocusReason);
            QTextCursor cursor = edit->textCursor();
            cursor.insertText(reference);
            edit->setTextCursor(cursor);
            qDebug().noquote() << QStringLiteral("Property inserted in %1: %2").arg(fieldName(edit), reference);
          });
          return;
        }
        if (!alive || chosen == nullptr || chosen != insert) {
          return;
        }
        QTimer::singleShot(0, edit, [edit, parameters] {
          const QPointer<QPlainTextEdit> field(edit);
          const std::optional<QString> name = askParameter(edit->window(), parametersOf(parameters));
          if (!field || !name) {
            return;
          }
          const QString reference = parameterReference(*name);
          edit->setFocus(Qt::OtherFocusReason);
          QTextCursor cursor = edit->textCursor();
          cursor.insertText(reference);
          edit->setTextCursor(cursor);
          qDebug().noquote() << QStringLiteral("Parameter inserted in %1: %2").arg(fieldName(edit), reference);
        });
      });
}

QString missingParametersText(const QStringList& missing) {
  if (missing.isEmpty()) {
    return QString();
  }
  if (missing.size() == 1) {
    return QObject::tr("This design has no parameter %1: the sheet shows its reference as written.")
        .arg(missing.first());
  }
  return QObject::tr("This design has no parameters %1: the sheet shows their references as written.")
      .arg(missing.join(QStringLiteral(", ")));
}

QLabel* missingParametersLabel(const QString& name) {
  auto* label = new QLabel;
  label->setObjectName(name);
  label->setWordWrap(true);
  label->setTextFormat(Qt::RichText);
  label->hide();
  return label;
}

void showMissingParameters(QLabel* label, const QString& text, const QJsonArray& parameters) {
  const QStringList missing = missingParameters(text, parameters);
  const QString message = missingParametersText(missing);
  const QString shown = message.isEmpty() ? QString() : noticeHtml(NoticeLevel::Warning, message, label->palette());
  if (shown == label->text()) {
    return;
  }
  label->setText(shown);
  label->setVisible(!message.isEmpty());
  if (!missing.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Missing parameters under %1: %2")
                              .arg(label->objectName(), missing.join(QStringLiteral(", ")));
  }
}

} // namespace mitcad::drawings
