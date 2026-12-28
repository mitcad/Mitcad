// SPDX-License-Identifier: MIT
#include "SymbolExportCard.hpp"

#include <algorithm>
#include <utility>

#include <QComboBox>
#include <QDebug>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QPainter>
#include <QPushButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../mcp/LogNames.hpp"
#include "SymbolPicture.hpp"
#include "SymbolTexts.hpp"

namespace mitcad::symbols {

namespace {

constexpr int kPictureHeight = 120;

} // namespace

// The selection with its base point's cross.
class SymbolPictureView : public QWidget {
public:
  explicit SymbolPictureView(QWidget* parent) : QWidget(parent) {
    setFixedHeight(uiRoomSize(kPictureHeight));
  }

  void setPicture(const QJsonObject& picture) {
    m_picture = picture;
    update();
  }

protected:
  void paintEvent(QPaintEvent* /*event*/) override {
    QPainter painter(this);
    paintSymbolPicture(painter, QRectF(rect()), m_picture, themeColor(ColorRole::Text, palette()),
                       palette().color(QPalette::Window), true);
  }

private:
  QJsonObject m_picture;
};

SymbolExportCard::SymbolExportCard(SymbolQuery query, Add add, QWidget* window, std::function<QRect()> area)
    : SymbolCard(window, std::move(area)), m_query(std::move(query)), m_add(std::move(add)) {
  setObjectName(QStringLiteral("symbolExport"));
  setTitle(tr("Export as Symbol"));
  auto* page = new QWidget(this);
  auto* column = new QVBoxLayout(page);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(8);
  m_picture = new SymbolPictureView(page);
  m_picture->setObjectName(QStringLiteral("symbolExportPicture"));
  m_picture->setToolTip(tr("The selection as the symbol, with its base point"));
  column->addWidget(m_picture);
  m_what = new QLabel(page);
  m_what->setObjectName(QStringLiteral("symbolExportSelection"));
  m_what->setWordWrap(true);
  column->addWidget(m_what);
  m_leftOut = new QLabel(page);
  m_leftOut->setObjectName(QStringLiteral("symbolExportLeftOut"));
  m_leftOut->setWordWrap(true);
  m_leftOut->hide();
  column->addWidget(m_leftOut);

  auto* form = new QFormLayout;
  form->setFieldGrowthPolicy(QFormLayout::ExpandingFieldsGrow);
  column->addLayout(form);
  m_name = new QLineEdit(page);
  m_name->setObjectName(QStringLiteral("symbolExportName"));
  m_name->setToolTip(tr("The symbol's name in its library"));
  form->addRow(tr("Name"), m_name);
  m_group = new QComboBox(page);
  m_group->setObjectName(QStringLiteral("symbolExportGroup"));
  m_group->setEditable(true);
  m_group->setInsertPolicy(QComboBox::NoInsert);
  m_group->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  m_group->setToolTip(tr("A group of the library or a new one; / makes a subgroup"));
  form->addRow(tr("Group"), m_group);
  m_words = new QLineEdit(page);
  m_words->setObjectName(QStringLiteral("symbolExportWords"));
  m_words->setToolTip(tr("Other words the symbol is found by"));
  form->addRow(tr("Search Words"), m_words);
  m_baseText = new QLabel(page);
  m_baseText->setObjectName(QStringLiteral("symbolExportBase"));
  m_baseText->setToolTip(tr("The point the symbol is placed by; click another one in the view"));
  form->addRow(tr("Base Point"), m_baseText);
  m_size = new QComboBox(page);
  m_size->setObjectName(QStringLiteral("symbolExportSize"));
  m_size->addItem(tr("True Size"), QStringLiteral("true"));
  m_size->addItem(tr("Paper Size"), QStringLiteral("paper"));
  m_size->setToolTip(tr("True Size follows the drawing's scale; Paper Size is the same on paper at every scale"));
  form->addRow(tr("Size"), m_size);
  m_library = new QComboBox(page);
  m_library->setObjectName(QStringLiteral("symbolExportLibrary"));
  for (const QString& key : {QStringLiteral("design"), QStringLiteral("my")}) {
    m_library->addItem(symbolLibraryTitle(key), key);
  }
  m_library->setToolTip(tr("This Design keeps it in the design's file, My Library on this computer for every design"));
  form->addRow(tr("Save To"), m_library);

  m_refusal = new QLabel(page);
  m_refusal->setObjectName(QStringLiteral("symbolExportRefusal"));
  m_refusal->setWordWrap(true);
  setErrorStyleSheet(m_refusal);
  m_refusal->hide();
  column->addWidget(m_refusal);
  column->addStretch(1);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, page);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setObjectName(QStringLiteral("symbolExportOk"));
  ok->setToolTip(tr("Saves the symbol; what is drawn stays as it is"));
  QPushButton* cancel = buttons->button(QDialogButtonBox::Cancel);
  cancel->setObjectName(QStringLiteral("symbolExportCancel"));
  cancel->setToolTip(tr("Closes the card without saving a symbol"));
  connect(buttons, &QDialogButtonBox::accepted, this, &SymbolExportCard::save);
  connect(buttons, &QDialogButtonBox::rejected, this, &SymbolCard::dismiss);
  column->addWidget(buttons);
  setContent(page);
  for (QWidget* each : {static_cast<QWidget*>(m_name), static_cast<QWidget*>(m_group),
                        static_cast<QWidget*>(m_group->lineEdit()), static_cast<QWidget*>(m_words),
                        static_cast<QWidget*>(m_size), static_cast<QWidget*>(m_library),
                        static_cast<QWidget*>(ok), static_cast<QWidget*>(cancel)}) {
    takeKeysOf(each);
  }
  for (const QLineEdit* field : {m_name, m_group->lineEdit(), m_words}) {
    connect(field, &QLineEdit::textEdited, this, [this] { refuse(QString()); });
  }
  connect(m_name, &QLineEdit::textEdited, this, &SymbolExportCard::fillFromName);
  connect(m_library, &QComboBox::currentIndexChanged, this, [this] {
    fillGroups();
    fillFromName();
    refuse(QString());
  });
  connect(this, &SymbolCard::closed, this,
          [] { qDebug().noquote() << QStringLiteral("Export as Symbol card closed"); });
}

QString SymbolExportCard::library() const { return m_library->currentData().toString(); }

void SymbolExportCard::fillGroups() {
  // The groups of the library it is saved in, what was typed kept.
  const QString typed = m_group->currentText();
  m_group->clear();
  const QJsonArray libraries =
      findSymbols(m_query, QString(), library(), 1).value(QStringLiteral("libraries")).toArray();
  for (const QJsonValue& group : libraries.at(0).toObject().value(QStringLiteral("groups")).toArray()) {
    m_group->addItem(group.toString());
  }
  m_group->setCurrentText(typed);
}

QJsonObject SymbolExportCard::sameName() const {
  const QString name = m_name->text().trimmed();
  if (name.isEmpty()) {
    return {};
  }
  for (const QJsonValue& symbol :
       findSymbols(m_query, name, library()).value(QStringLiteral("symbols")).toArray()) {
    if (symbol.toObject().value(QStringLiteral("name")).toString().compare(name, Qt::CaseInsensitive) == 0) {
      return symbol.toObject();
    }
  }
  return {};
}

void SymbolExportCard::fillFromName() {
  const QJsonObject same = sameName();
  const QString group = same.value(QStringLiteral("group")).toString();
  const QString words = same.value(QStringLiteral("words")).toString();
  const int size = std::max(0, m_size->findData(same.value(QStringLiteral("size")).toString()));
  if (m_group->currentText() == m_filledGroup) {
    m_group->setCurrentText(group);
  }
  if (m_words->text() == m_filledWords) {
    m_words->setText(words);
  }
  if (m_size->currentIndex() == m_filledSize) {
    m_size->setCurrentIndex(size);
  }
  m_filledGroup = group;
  m_filledWords = words;
  m_filledSize = size;
}

QString SymbolExportCard::start(const QJsonObject& selection, int count) {
  m_selection = selection;
  m_count = count;
  m_base.reset();
  m_clicked = false;
  const QString why = look();
  if (!why.isEmpty()) {
    return why;
  }
  m_group->setCurrentText(QString());
  m_words->clear();
  m_size->setCurrentIndex(0);
  m_filledGroup.clear();
  m_filledWords.clear();
  m_filledSize = 0;
  m_library->setCurrentIndex(0);
  fillGroups();
  fillFromName(); // a block alone comes with its name
  refuse(QString());
  open();
  return QString();
}

QString SymbolExportCard::look() {
  QJsonObject ask = m_selection;
  ask.insert(QStringLiteral("query"), QStringLiteral("symbol_selection"));
  ask.insert(QStringLiteral("pixels"), kPictureHeight);
  if (m_base) {
    ask.insert(QStringLiteral("base"), QJsonArray{m_base->x(), m_base->y()});
  }
  const QJsonObject answer = m_query(ask);
  if (!answer.contains(QStringLiteral("base"))) {
    const QString why = answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString();
    return why.isEmpty() ? tr("The selection cannot be a symbol.") : why;
  }
  const QJsonArray at = answer.value(QStringLiteral("base")).toArray();
  if (!m_base) {
    m_base = QPointF(at.at(0).toDouble(), at.at(1).toDouble());
    m_name->setText(answer.value(QStringLiteral("name")).toString());
  }
  m_picture->setPicture(answer);
  const int leftOut = answer.value(QStringLiteral("left_out")).toInt();
  m_what->setText(tr("%n object(s) selected", nullptr, m_count));
  m_leftOut->setText(leftOut > 0 ? tr("%n that cannot be in a symbol left out", nullptr, leftOut) : QString());
  m_leftOut->setVisible(leftOut > 0);
  if (m_clicked) {
    m_baseText->setText(tr("The point clicked"));
  } else if (answer.value(QStringLiteral("name")).isString()) {
    m_baseText->setText(tr("The block's own"));
  } else {
    m_baseText->setText(tr("Middle of the selection"));
  }
  return QString();
}

void SymbolExportCard::opened() {
  qDebug().noquote() << QStringLiteral("Export as Symbol card shown: %1 objects, base point at %2,%3")
                            .arg(m_count)
                            .arg(m_base->x())
                            .arg(m_base->y());
  setHeights(heightForContent(content()->sizeHint().height()), 0);
  m_name->setFocus(Qt::OtherFocusReason);
  m_name->selectAll();
}

void SymbolExportCard::entered() { save(); }

void SymbolExportCard::accept() {
  if (isOpen()) {
    save();
  }
}

void SymbolExportCard::setBase(QPointF at) {
  if (!isOpen()) {
    return;
  }
  const std::optional<QPointF> before = m_base;
  m_base = at;
  m_clicked = true;
  const QString why = look();
  if (!why.isEmpty()) {
    m_base = before;
    refuse(why);
    return;
  }
  qDebug().noquote() << QStringLiteral("Export as Symbol base point: %1,%2").arg(at.x()).arg(at.y());
}

void SymbolExportCard::refuse(const QString& why) {
  if (why.isEmpty() && m_refusal->isHidden()) {
    return;
  }
  m_refusal->setText(why);
  m_refusal->setVisible(!why.isEmpty());
  if (isOpen()) {
    setHeights(heightForContent(content()->sizeHint().height()), 0);
  }
  if (!why.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Export as Symbol refused: %1").arg(logname::text(why));
  }
}

void SymbolExportCard::save() {
  const QString name = m_name->text().trimmed();
  if (name.isEmpty()) {
    refuse(tr("Type a name for the symbol."));
    m_name->setFocus(Qt::OtherFocusReason);
    return;
  }
  // A symbol of that name: replaced only when the user says so.
  bool replace = false;
  if (!sameName().isEmpty()) {
    const auto answer =
        sheetQuestion(this, tr("Export as Symbol"),
                      tr("%1 has a symbol named %2 already. Replace it?").arg(m_library->currentText(), name) +
                          QStringLiteral("\n\n") +
                          tr("The symbols placed from it stay as they are until Update from Library."),
                      QMessageBox::Yes | QMessageBox::No, QMessageBox::No);
    if (answer != QMessageBox::Yes) {
      m_name->setFocus(Qt::OtherFocusReason);
      return;
    }
    replace = true;
  }
  QJsonObject command = m_selection;
  command.insert(QStringLiteral("cmd"), QStringLiteral("symbol.add"));
  command.insert(QStringLiteral("library"), library());
  command.insert(QStringLiteral("name"), name);
  command.insert(QStringLiteral("group"), m_group->currentText().trimmed());
  command.insert(QStringLiteral("words"), m_words->text().trimmed());
  command.insert(QStringLiteral("size"), m_size->currentData().toString());
  command.insert(QStringLiteral("base"), QJsonArray{m_base->x(), m_base->y()});
  command.insert(QStringLiteral("replace"), replace);
  const QString why = m_add(command);
  if (!why.isEmpty()) {
    refuse(why);
    return;
  }
  qDebug().noquote() << QStringLiteral("Export as Symbol saved: %1 in %2").arg(name, library());
  dismiss();
}

} // namespace mitcad::symbols
