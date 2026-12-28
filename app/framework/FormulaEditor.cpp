// SPDX-License-Identifier: MIT
#include "FormulaEditor.hpp"
#include "Diagnostics.hpp"
#include "ModelMessages.hpp"

#include <algorithm>
#include <exception>
#include <functional>
#include <utility>
#include <vector>

#include <QCheckBox>
#include <QComboBox>
#include <QColor>
#include <QDialogButtonBox>
#include <QFont>
#include <QFontDatabase>
#include <QFormLayout>
#include <QApplication>
#include <QFontMetrics>
#include <QHash>
#include <QPainter>
#include <QPalette>
#include <QStyle>
#include <QStyleOptionViewItem>
#include <QSyntaxHighlighter>
#include <QTextCharFormat>
#include <QHeaderView>
#include <QHBoxLayout>
#include <QLabel>
#include <QKeyEvent>
#include <QLineEdit>
#include <QListWidget>
#include <QMouseEvent>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QRegularExpression>
#include <QShowEvent>
#include <QTextBlock>
#include <QTextCursor>
#include <QTextEdit>
#include <QTimer>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "Dialogs.hpp"
#include "FitToScreen.hpp"
#include "PanelTree.hpp"
#include "Theme.hpp"
#include "WindowStyle.hpp"
#include "../platform/NativeDialogs.hpp"

namespace mitcad {
namespace {

class FormulaText : public QPlainTextEdit, public NativeTextEditorCommands {
public:
  std::function<void(int)> hovered;
  std::function<bool(QKeyEvent*)> keyCommand;
  std::function<QListWidget*()> completions;
  std::function<void(int)> completeRow;
  bool nativeTextKey(QKeyEvent* event) override { return keyCommand && keyCommand(event); }
  QListWidget* nativeTextCompletions() const override { return completions ? completions() : nullptr; }
  void nativeTextComplete(int row) override { if (completeRow) completeRow(row); }
  explicit FormulaText(QWidget* parent = nullptr) : QPlainTextEdit(parent) {
    viewport()->setMouseTracking(true);
    setMouseTracking(true);
  }
protected:
  void mouseMoveEvent(QMouseEvent* event) override {
    QPlainTextEdit::mouseMoveEvent(event);
    if (hovered) hovered(cursorForPosition(event->position().toPoint()).position());
  }
};

QString limitText(const QJsonObject& limits, const char* name) {
  return limits.value(QLatin1String(name)).toString();
}

// The text's UTF-16 position of each UTF-8 byte offset (the model's
// ranges), and its length after the last.
std::vector<int> utf16Positions(const QString& text) {
  std::vector<int> at;
  at.reserve(static_cast<std::size_t>(text.size()) * 2 + 1);
  for (int i = 0; i < text.size();) {
    const bool pair = text.at(i).isHighSurrogate() && i + 1 < text.size() && text.at(i + 1).isLowSurrogate();
    const char32_t code = pair ? QChar::surrogateToUcs4(text.at(i), text.at(i + 1)) : text.at(i).unicode();
    const int bytes = code < 0x80 ? 1 : code < 0x800 ? 2 : code < 0x10000 ? 3 : 4;
    for (int b = 0; b < bytes; ++b) {
      at.push_back(i);
    }
    i += pair ? 2 : 1;
  }
  at.push_back(static_cast<int>(text.size()));
  return at;
}

// Where a unit may be typed (mitcad#2179): a word right after a number, a
// name or `)` that is no function's name (`30 m|`, `(a + b) i|`).
bool unitPlace(const QString& text, const NameFragment& fragment) {
  if (fragment.active || fragment.assigned || fragment.typed.isEmpty() || fragment.length == 0 ||
      !text.at(fragment.start).isLetter()) {
    return false;
  }
  int before = fragment.start - 1;
  while (before >= 0 && text.at(before).isSpace()) {
    --before;
  }
  int after = fragment.start + fragment.length;
  while (after < text.size() && text.at(after).isSpace()) {
    ++after;
  }
  if (after < text.size() && text.at(after) == QLatin1Char('(')) {
    return false;
  }
  if (before < 0) {
    return false;
  }
  const QChar c = text.at(before);
  return c.isLetterOrNumber() || c == QLatin1Char('_') || c == QLatin1Char(')');
}

// A completion row's parts beside its text (mitcad#5966): Qt::UserRole is
// what is put in (the name), these the linked parameter a linked parameter
// measures ("from Tube_Diameter") and what the row is ("parameter, 25.7 mm").
constexpr int kCompletionSourceRole = Qt::UserRole + 1;
constexpr int kCompletionAboutRole = Qt::UserRole + 2;

// Edit Formula's completion rows (mitcad#5966): the panels' list rows
// (stylePanelListRows: the selected row the accent band, its text in the
// row's own colour). A linked parameter's row has, after its name, the linked
// parameter it measures in TextSecondary, a gap of two spaces after the name,
// then what the row is in the row's text colour (docs/ui-reference/lists.md,
// Lists and trees rule 7): what the row is is cut first where the row ends,
// then the source with "…", and the source is left out when the name alone
// fills the row. The row's text holds the whole line (its accessible text and
// the macOS list's), its tooltip the sentence; only the name is put in.
class CompletionRowDelegate : public PanelListRowDelegate {
public:
  using PanelListRowDelegate::PanelListRowDelegate;

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    PanelListRowDelegate::paint(painter, option, index);
    const QString source = index.data(kCompletionSourceRole).toString();
    if (source.isEmpty()) {
      return;
    }
    QStyleOptionViewItem item(option);
    initStyleOption(&item, index);
    const QWidget* widget = item.widget;
    const QStyle* style = widget != nullptr ? widget->style() : QApplication::style();
    const QRect textRect = style->subElementRect(QStyle::SE_ItemViewItemText, &item, widget);
    const int margin = style->pixelMetric(QStyle::PM_FocusFrameHMargin, nullptr, widget) + 1;
    const QFontMetrics metrics(item.font);
    const int space = metrics.horizontalAdvance(QLatin1Char(' '));
    const int right = textRect.right() - margin;
    int left = textRect.left() + margin + metrics.horizontalAdvance(item.text) + 2 * space;
    if (left >= right) {
      return; // the name alone fills the row
    }
    const QString shownSource = metrics.elidedText(source, Qt::ElideRight, right - left);
    if (shownSource.isEmpty() || shownSource == QString(QChar(0x2026))) {
      return; // no room for any of it
    }
    painter->save();
    painter->setFont(item.font);
    painter->setPen(themeColor(ColorRole::TextSecondary, option.palette));
    painter->drawText(QRect(left, textRect.top(), right - left, textRect.height()), Qt::AlignLeft | Qt::AlignVCenter,
                      shownSource);
    left += metrics.horizontalAdvance(shownSource) + 4 * space;
    const QString about = left < right
        ? metrics.elidedText(index.data(kCompletionAboutRole).toString(), Qt::ElideRight, right - left)
        : QString();
    if (!about.isEmpty()) {
      const QPalette::ColorGroup group = !item.state.testFlag(QStyle::State_Enabled) ? QPalette::Disabled
                                         : item.state.testFlag(QStyle::State_Active) ? QPalette::Active
                                                                                     : QPalette::Inactive;
      painter->setPen(item.palette.color(group, QPalette::Text));
      painter->drawText(QRect(left, textRect.top(), right - left, textRect.height()), Qt::AlignLeft | Qt::AlignVCenter,
                        about);
    }
    painter->restore();
  }

protected:
  // A linked parameter's row: the style draws its name alone, paint() the
  // rest after it.
  void initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const override {
    PanelListRowDelegate::initStyleOption(option, index);
    if (!index.data(kCompletionSourceRole).toString().isEmpty()) {
      option->text = index.data(Qt::UserRole).toString();
    }
  }
};

} // namespace

// The formula's colours (mitcad#2179): the pieces the model's tokenizer
// gives, in UTF-16 positions of the whole text, each block coloured by the
// pieces over it.
class FormulaHighlighter : public QSyntaxHighlighter {
public:
  struct Piece {
    int start = 0;
    int end = 0;
    QString kind;
  };

  explicit FormulaHighlighter(QPlainTextEdit* editor) : QSyntaxHighlighter(editor->document()), m_editor(editor) {}

  void setPieces(std::vector<Piece> pieces) {
    m_pieces = std::move(pieces);
    rehighlight();
  }
  const std::vector<Piece>& pieces() const { return m_pieces; }

protected:
  void highlightBlock(const QString& text) override {
    const int from = currentBlock().position();
    const int to = from + static_cast<int>(text.size());
    const QPalette palette = m_editor->palette();
    for (const Piece& piece : m_pieces) {
      if (piece.end <= from || piece.start >= to) {
        continue;
      }
      const int start = std::max(piece.start, from);
      const int end = std::min(piece.end, to);
      setFormat(start - from, end - start, formulaTokenFormat(piece.kind, palette));
    }
  }

private:
  QPlainTextEdit* m_editor;
  std::vector<Piece> m_pieces;
};

QColor formulaTokenColor(const QString& kind, const QPalette& palette) {
  static const QHash<QString, ColorRole> roles = {
      {QStringLiteral("name"), ColorRole::FormulaName},       {QStringLiteral("local"), ColorRole::FormulaName},
      {QStringLiteral("table"), ColorRole::FormulaName},      {QStringLiteral("column"), ColorRole::FormulaName},
      {QStringLiteral("function"), ColorRole::FormulaFunction}, {QStringLiteral("keyword"), ColorRole::FormulaKeyword},
      {QStringLiteral("number"), ColorRole::FormulaNumber},   {QStringLiteral("unit"), ColorRole::FormulaUnit},
      {QStringLiteral("operator"), ColorRole::FormulaOperator}, {QStringLiteral("bracket"), ColorRole::FormulaOperator},
      {QStringLiteral("separator"), ColorRole::FormulaOperator}, {QStringLiteral("text"), ColorRole::FormulaString},
      {QStringLiteral("unknown"), ColorRole::ErrorText},      {QStringLiteral("error"), ColorRole::ErrorText},
  };
  return themeColor(roles.value(kind, ColorRole::Text), palette);
}

QTextCharFormat formulaTokenFormat(const QString& kind, const QPalette& palette) {
  QTextCharFormat format;
  format.setForeground(formulaTokenColor(kind, palette));
  if (kind == QLatin1String("keyword")) {
    format.setFontWeight(QFont::Bold);
  }
  if (kind == QLatin1String("unknown") || kind == QLatin1String("error")) {
    format.setUnderlineStyle(QTextCharFormat::WaveUnderline);
    format.setUnderlineColor(themeColor(ColorRole::ErrorBorder, palette));
  }
  return format;
}

QString formulaKindName(ParameterKind kind) {
  return kind == ParameterKind::Text ? QStringLiteral("text") :
         kind == ParameterKind::Angle ? QStringLiteral("angle") :
         kind == ParameterKind::Ratio ? QStringLiteral("ratio") :
         kind == ParameterKind::Unitless ? QStringLiteral("unitless") : QStringLiteral("length");
}

QString formulaSignatureHtml(const QJsonObject& signature) {
  if (signature.isEmpty()) return {};
  const QJsonArray arguments = signature.value(QStringLiteral("arguments")).toArray();
  const int active = std::min(signature.value(QStringLiteral("argument")).toInt(), int(arguments.size()) - 1);
  QStringList text;
  for (int i = 0; i < arguments.size(); ++i) {
    const QString argument = arguments.at(i).toString().toHtmlEscaped();
    text << (i == active ? QStringLiteral("<b><u>%1</u></b>").arg(argument) : argument);
  }
  return QStringLiteral("%1(%2)").arg(signature.value(QStringLiteral("name")).toString().toHtmlEscaped(),
                                       text.join(QStringLiteral("; ")));
}

FormulaEditor::FormulaEditor(ParameterSource source, ParameterFieldOptions options, const QString& expression,
                             QWidget* parent)
    : QDialog(parent), m_source(std::move(source)), m_options(std::move(options)) {
  setWindowTitle(tr("Formula Editor"));
  setObjectName(QStringLiteral("formulaEditor"));
  auto* layout = new QVBoxLayout(this);
  auto* about = new QLabel(tr("The formula text is the value. Insert a function or template, then edit it freely."));
  about->setWordWrap(true);
  layout->addWidget(about);
  auto* search = new QLineEdit;
  search->setObjectName(QStringLiteral("formulaFunctionSearch"));
  search->setPlaceholderText(tr("Search functions, descriptions and examples"));
  layout->addWidget(search);
  m_functions = new QTreeWidget;
  panel::setCompactIndentation(m_functions, panel::Indent::Flat);
  m_functions->setObjectName(QStringLiteral("formulaFunctions"));
  m_functions->setColumnCount(3);
  m_functions->setHeaderLabels({tr("Function"), tr("Description"), tr("Example")});
  m_functions->setRootIsDecorated(false);
  m_functions->setMaximumHeight(150);
  m_functions->header()->setStretchLastSection(false);
  m_functions->header()->setSectionResizeMode(0,QHeaderView::ResizeToContents);
  m_functions->header()->setSectionResizeMode(1,QHeaderView::Stretch);
  m_functions->header()->setSectionResizeMode(2,QHeaderView::Stretch);
  layout->addWidget(m_functions);
  auto* actions = new QHBoxLayout;
  auto* templates = new QComboBox;
  templates->setObjectName(QStringLiteral("formulaTemplates"));
  templates->addItems({tr("Choose a template"), tr("How many fit"), tr("Spacing for N items"),
                       tr("Even count"), tr("Odd count"), tr("Round to a step"), tr("Keep within limits")});
  actions->addWidget(templates, 1);
  auto* indent = new QPushButton(tr("Indent LET"));
  indent->setObjectName(QStringLiteral("formulaIndent"));
  actions->addWidget(indent);
  layout->addLayout(actions);
  auto* editor = new FormulaText;
  m_expression = editor;
  m_expression->setObjectName(QStringLiteral("formulaText"));
  m_expression->setAccessibleName(tr("Formula text"));
  m_expression->setPlainText(expression);
  m_expression->setMinimumHeight(110);
  m_expression->setLineWrapMode(QPlainTextEdit::WidgetWidth);
  // A code editor (mitcad#2179): a fixed-pitch font and the tokens' colours.
  m_expression->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
  m_highlighter = new FormulaHighlighter(m_expression);
  layout->addWidget(m_expression, 1);
  m_signature = new QLabel;
  m_signature->setObjectName(QStringLiteral("formulaSignature"));
  m_signature->setTextFormat(Qt::RichText);
  m_signature->setWordWrap(true);
  m_value = new QLabel;
  m_value->setObjectName(QStringLiteral("formulaValue"));
  m_part = new QLabel;
  m_part->setObjectName(QStringLiteral("formulaPartValue"));
  m_part->setWordWrap(true);
  m_error = new QLabel;
  m_error->setObjectName(QStringLiteral("formulaError"));
  m_error->setWordWrap(true);
  setErrorStyleSheet(m_error);
  for (QLabel* label : {m_signature, m_value, m_part, m_error}) layout->addWidget(label);
  auto* limits = new QFormLayout;
  m_min = new QLineEdit;
  m_min->setObjectName(QStringLiteral("formulaMin"));
  m_max = new QLineEdit;
  m_max->setObjectName(QStringLiteral("formulaMax"));
  m_step = new QLineEdit;
  m_step->setObjectName(QStringLiteral("formulaStep"));
  m_strict = new QCheckBox(tr("Refuse values outside the limits"));
  m_strict->setObjectName(QStringLiteral("formulaStrict"));
  QString limitProblem;
  try {
    if (!m_options.own.isEmpty() && m_source.parameters) {
      for (const QJsonValue& value : m_source.parameters()) {
        const QJsonObject parameter = value.toObject();
        if (parameter.value(QStringLiteral("name")).toString() == m_options.own &&
            parameter.value(QStringLiteral("kind")).toString() != QStringLiteral("reference")) {
          m_canLimit = true;
          m_originalLimits = parameter.value(QStringLiteral("limits")).toObject();
          if (m_source.limitProblem) {
            limitProblem=m_source.limitProblem(parameter);
            m_canLimit=limitProblem.isEmpty();
          }
          break;
        }
      }
    }
  } catch (const std::exception&) {}
  m_min->setText(limitText(m_originalLimits, "min"));
  m_max->setText(limitText(m_originalLimits, "max"));
  m_step->setText(limitText(m_originalLimits, "step"));
  m_strict->setChecked(m_originalLimits.value(QStringLiteral("strict")).toBool());
  for (QLineEdit* field : {m_min, m_max, m_step}) field->setEnabled(m_canLimit);
  m_strict->setEnabled(m_canLimit);
  limits->addRow(tr("Minimum:"), m_min);
  limits->addRow(tr("Maximum:"), m_max);
  limits->addRow(tr("Step:"), m_step);
  limits->addRow(m_strict);
  if (!m_canLimit) {
    auto* hint = new QLabel(limitProblem.isEmpty()
        ? tr("Limits belong to a saved parameter. Create one or select one in Edit Parameters.") : limitProblem);
    hint->setWordWrap(true);
    limits->addRow(hint);
  }
  layout->addLayout(limits);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  m_buttons = buttons;
  layout->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::accepted, this, &FormulaEditor::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  connect(search, &QLineEdit::textChanged, this, &FormulaEditor::filterFunctions);
  connect(m_functions, &QTreeWidget::itemDoubleClicked, this, [this](QTreeWidgetItem* item) { insertFunction(item); });
  connect(templates, &QComboBox::currentIndexChanged, this, &FormulaEditor::insertTemplate);
  connect(indent, &QPushButton::clicked, this, &FormulaEditor::indentLet);
  auto* debounce = new QTimer(this);
  debounce->setSingleShot(true);
  debounce->setInterval(120);
  connect(m_expression, &QPlainTextEdit::textChanged, debounce, [debounce] { debounce->start(); });
  connect(m_expression, &QPlainTextEdit::cursorPositionChanged, debounce, [debounce] { debounce->start(); });
  connect(debounce, &QTimer::timeout, this, &FormulaEditor::updateHelp);
  // The colours follow each change at once, the marks each caret move.
  connect(m_expression, &QPlainTextEdit::textChanged, this, &FormulaEditor::updateTokens);
  connect(m_expression, &QPlainTextEdit::cursorPositionChanged, this, &FormulaEditor::updateMarks);
  editor->hovered = [this](int at) { inspectAt(at); };
  // Completion (mitcad#667): a list of its own under the caret, without
  // the keyboard, so that the text keeps it.
  m_completions = new QListWidget(this);
  m_completions->setObjectName(QStringLiteral("formulaCompletions"));
  m_completions->setFocusPolicy(Qt::NoFocus);
  m_completions->setSelectionMode(QAbstractItemView::SingleSelection);
  m_completions->setUniformItemSizes(true);
  // The panels' list rows, a linked parameter's source in TextSecondary
  // (mitcad#5966, CompletionRowDelegate).
  stylePanelListRows(m_completions);
  m_completions->setItemDelegate(new CompletionRowDelegate(m_completions));
  m_completions->hide();
  connect(m_completions, &QListWidget::itemClicked, this, [this](QListWidgetItem* item) { complete(item); });
  editor->keyCommand = [this](QKeyEvent* event) { return eventFilter(m_expression, event); };
  editor->completions = [this] { return m_completions; };
  editor->completeRow = [this](int row) { complete(m_completions->item(row)); };
  m_expression->installEventFilter(this);
  // The list opens on what is typed only; a caret moved by the arrows or a
  // click closes it (its keys are then the text's again).
  connect(m_expression, &QPlainTextEdit::textChanged, this, [this] {
    if (m_typing != 0) {
      updateCompletions(m_typing == 1);
    }
  });
  connect(m_expression, &QPlainTextEdit::cursorPositionChanged, this, [this] {
    if (m_typing == 0 && !m_completing) {
      hideCompletions();
    }
  });
  loadCompletions();
  filterFunctions({});
  updateTokens();
  updateHelp();
  fitWindowToContents(this);
  m_expression->setFocus();
}

QString FormulaEditor::expression() const { return m_expression->toPlainText().trimmed(); }

QSize FormulaEditor::sizeHint() const {
  // A multiline editor needs a reading width of its own. The fitting helper
  // caps this preference to the available screen instead of shrinking to a
  // word-wrapped label's narrow natural hint.
  return QSize(760,720).expandedTo(minimumSizeHint());
}

void FormulaEditor::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  fitWindowToContents(this);
  QTimer::singleShot(0, this, &FormulaEditor::logButtons);
}

void FormulaEditor::logButtons() {
  if (!uiPlacesLogged()) {
    return;
  }
  // In the main window's coordinates, as the other logged places.
  QWidget* top = window();
  while (top->parentWidget() != nullptr) {
    top = top->parentWidget()->window();
  }
  const QPoint origin = top->mapToGlobal(QPoint(0, 0));
  for (const auto& entry : {qMakePair(QStringLiteral("OK"), QDialogButtonBox::Ok),
                            qMakePair(QStringLiteral("Cancel"), QDialogButtonBox::Cancel)}) {
    if (QPushButton* button = m_buttons->button(entry.second)) {
      const QPoint at = button->mapToGlobal(button->rect().center()) - origin;
      qDebug().noquote() << QStringLiteral("Formula editor %1 at %2,%3").arg(entry.first).arg(at.x()).arg(at.y());
    }
  }
}

bool FormulaEditor::limitsChanged() const {
  return m_canLimit && (m_min->text().trimmed() != limitText(m_originalLimits,"min") ||
      m_max->text().trimmed() != limitText(m_originalLimits,"max") ||
      m_step->text().trimmed() != limitText(m_originalLimits,"step") ||
      m_strict->isChecked() != m_originalLimits.value(QStringLiteral("strict")).toBool());
}

QJsonObject FormulaEditor::parameterCommand() const {
  QJsonObject command{{QStringLiteral("cmd"),QStringLiteral("set_parameter")},
                      {QStringLiteral("name"),m_options.own}, {QStringLiteral("expression"),expression()}};
  for (const auto& field : {qMakePair(QStringLiteral("min"),m_min),qMakePair(QStringLiteral("max"),m_max),
                           qMakePair(QStringLiteral("step"),m_step)}) {
    command.insert(field.first,field.second->text().trimmed().isEmpty() ? QJsonValue() : QJsonValue(field.second->text().trimmed()));
  }
  command.insert(QStringLiteral("strict"),m_strict->isChecked());
  return command;
}

QJsonObject FormulaEditor::help(int position, int end) const {
  if (!m_source.query) return {};
  const QString text = m_expression->toPlainText();
  QJsonObject query{{QStringLiteral("query"),QStringLiteral("formula_help")}, {QStringLiteral("expression"),text},
                    {QStringLiteral("cursor"),int(text.left(position).toUtf8().size())},
                    {QStringLiteral("kind"),formulaKindName(m_options.kind)}};
  if (end >= 0) query.insert(QStringLiteral("selection_end"),int(text.left(end).toUtf8().size()));
  if (m_canLimit) query.insert(QStringLiteral("parameter"),m_options.own);
  // An equation curve's variable (mitcad#2237).
  if (!m_options.variable.isEmpty()) query.insert(QStringLiteral("variable"), m_options.variable);
  // A variable with a unit (mitcad#2264).
  if (!m_options.variable.isEmpty() && !m_options.variableUnit.isEmpty() &&
      m_options.variableUnit != QLatin1String("none")) {
    query.insert(QStringLiteral("variable_unit"), m_options.variableUnit);
  }
  // A copied curve's own units (mitcad#6908).
  if (!m_options.variable.isEmpty() && !m_options.expressionUnits.isEmpty()) {
    query.insert(QStringLiteral("expression_units"), m_options.expressionUnits);
  }
  return m_source.query(query);
}

void FormulaEditor::updateHelp() {
  try {
    const QTextCursor cursor=m_expression->textCursor();
    const QJsonObject value=help(cursor.selectionStart(),cursor.selectionEnd());
    m_signature->setText(formulaSignatureHtml(value.value(QStringLiteral("signature")).toObject()));
    m_value->setText(tr("Value: %1").arg(value.value(QStringLiteral("result")).toObject().value(QStringLiteral("text")).toString()));
    const QJsonObject error=value.value(QStringLiteral("error")).toObject();
    m_error->setText(error.value(QStringLiteral("message")).toString());
    m_errorStart=-1;
    m_errorEnd=-1;
    if (!error.isEmpty()) {
      const QByteArray bytes=m_expression->toPlainText().toUtf8();
      m_errorStart=int(QString::fromUtf8(bytes.left(error.value(QStringLiteral("start")).toInt())).size());
      m_errorEnd=int(QString::fromUtf8(bytes.left(error.value(QStringLiteral("end")).toInt())).size());
    }
    updateMarks();
    inspectAt(cursor.selectionStart(),cursor.selectionEnd());
    qDebug().noquote() << QStringLiteral("Formula signature: %1").arg(m_signature->text());
  } catch (const std::exception& error) {
    m_error->setText(mitcad::modelMessage(error.what()));
    m_signature->clear();
    m_value->clear();
    m_part->clear();
    m_errorStart=-1;
    m_errorEnd=-1;
    updateMarks();
  }
}

void FormulaEditor::updateTokens() {
  if (m_updatingTokens || m_highlighter == nullptr) {
    return;
  }
  m_updatingTokens = true;
  std::vector<FormulaHighlighter::Piece> pieces;
  const QString text = m_expression->toPlainText();
  if (m_source.query && !text.trimmed().isEmpty()) {
    try {
      QJsonObject tokens{{QStringLiteral("query"), QStringLiteral("formula_help")},
                         {QStringLiteral("expression"), text},
                         {QStringLiteral("kind"), formulaKindName(m_options.kind)},
                         {QStringLiteral("tokens_only"), true}};
      // An equation curve's variable is a known name (mitcad#2237).
      if (!m_options.variable.isEmpty()) {
        tokens.insert(QStringLiteral("variable"), m_options.variable);
      }
      const QJsonObject answer = m_source.query(tokens);
      const std::vector<int> at = utf16Positions(text);
      const auto position = [&at](int byte) {
        return at[static_cast<std::size_t>(std::clamp(byte, 0, static_cast<int>(at.size()) - 1))];
      };
      for (const QJsonValue& value : answer.value(QStringLiteral("tokens")).toArray()) {
        const QJsonObject token = value.toObject();
        pieces.push_back({position(token.value(QStringLiteral("start")).toInt()),
                          position(token.value(QStringLiteral("end")).toInt()),
                          token.value(QStringLiteral("kind")).toString()});
      }
    } catch (const std::exception&) {
      // A job computes the model: no colours until it answers again.
    }
  }
  m_highlighter->setPieces(std::move(pieces));
  m_updatingTokens = false;
  updateMarks();
}

void FormulaEditor::updateMarks() {
  if (m_highlighter == nullptr) {
    return;
  }
  const QPalette palette = m_expression->palette();
  QList<QTextEdit::ExtraSelection> marks;
  // The line with the caret, under everything else.
  QTextEdit::ExtraSelection line;
  line.format.setBackground(themeColor(ColorRole::FormulaLine, palette));
  line.format.setProperty(QTextFormat::FullWidthSelection, true);
  line.cursor = m_expression->textCursor();
  line.cursor.clearSelection();
  marks << line;
  // The bracket at the caret (after it, else before it) and its match.
  const std::vector<FormulaHighlighter::Piece>& pieces = m_highlighter->pieces();
  const QString text = m_expression->toPlainText();
  const int caret = m_expression->textCursor().position();
  int at = -1;
  for (int i = 0; i < static_cast<int>(pieces.size()); ++i) {
    const FormulaHighlighter::Piece& piece = pieces[static_cast<std::size_t>(i)];
    if (piece.kind != QLatin1String("bracket")) {
      continue;
    }
    if (piece.start == caret) {
      at = i;
      break;
    }
    if (piece.end == caret) {
      at = i;
    }
  }
  if (at >= 0 && pieces[static_cast<std::size_t>(at)].start < text.size()) {
    const bool opening = text.at(pieces[static_cast<std::size_t>(at)].start) == QLatin1Char('(');
    const int step = opening ? 1 : -1;
    int depth = 0;
    int match = -1;
    for (int i = at; i >= 0 && i < static_cast<int>(pieces.size()); i += step) {
      const FormulaHighlighter::Piece& piece = pieces[static_cast<std::size_t>(i)];
      if (piece.kind != QLatin1String("bracket") || piece.start >= text.size()) {
        continue;
      }
      depth += (text.at(piece.start) == QLatin1Char('(')) == opening ? 1 : -1;
      if (depth == 0) {
        match = i;
        break;
      }
    }
    if (match >= 0) {
      for (const int index : {at, match}) {
        QTextEdit::ExtraSelection bracket;
        bracket.format.setBackground(themeColor(ColorRole::FormulaBracket, palette));
        bracket.cursor = m_expression->textCursor();
        bracket.cursor.setPosition(pieces[static_cast<std::size_t>(index)].start);
        bracket.cursor.setPosition(pieces[static_cast<std::size_t>(index)].end, QTextCursor::KeepAnchor);
        marks << bracket;
      }
    }
  }
  // The error's range, over the colours: a wavy underline only, so that
  // the text keeps its colours under it.
  if (m_errorStart >= 0 && m_errorEnd >= m_errorStart && m_errorEnd <= text.size()) {
    QTextEdit::ExtraSelection mark;
    mark.cursor = m_expression->textCursor();
    mark.cursor.setPosition(m_errorStart);
    mark.cursor.setPosition(m_errorEnd, QTextCursor::KeepAnchor);
    mark.format.setUnderlineStyle(QTextCharFormat::WaveUnderline);
    mark.format.setUnderlineColor(themeColor(ColorRole::ErrorBorder, palette));
    marks << mark;
  }
  m_expression->setExtraSelections(marks);
}

QString FormulaEditor::tokenKindAt(int position) const {
  if (m_highlighter != nullptr) {
    for (const FormulaHighlighter::Piece& piece : m_highlighter->pieces()) {
      if (piece.start <= position && position < piece.end) {
        return piece.kind;
      }
    }
  }
  return {};
}

void FormulaEditor::changeEvent(QEvent* event) {
  QDialog::changeEvent(event);
  // The light or dark theme's colours.
  if ((event->type() == QEvent::PaletteChange || event->type() == QEvent::StyleChange) && m_highlighter != nullptr) {
    m_highlighter->rehighlight();
    updateMarks();
  }
}

void FormulaEditor::inspectAt(int position,int end) {
  try {
    const QJsonObject answer=help(position,end);
    const QJsonObject part=answer.value(QStringLiteral("selection")).toObject();
    const QByteArray bytes=m_expression->toPlainText().toUtf8();
    const QString source=QString::fromUtf8(bytes.mid(part.value(QStringLiteral("start")).toInt(),
        part.value(QStringLiteral("end")).toInt()-part.value(QStringLiteral("start")).toInt()));
    const QJsonValue error=part.value(QStringLiteral("error"));
    const QString value=error.isString() ? mitcad::modelMessage(error.toString())
                                         : part.value(QStringLiteral("text")).toString();
    QString shown=part.isEmpty() ? QString() : QStringLiteral("%1 → %2").arg(source,value);
    // A reference of a linked parameter names the linked parameter it
    // measures (mitcad#5898), found by the reference, not by its value.
    if (!shown.isEmpty()) {
      if (const SuggestedParameter* parameter=
              parameterNamed(m_parameters,inspectedName(m_expression->toPlainText(),answer))) {
        const QString linked=linkedSourceSentence(*parameter);
        if (!linked.isEmpty()) shown+=QLatin1Char('\n')+linked;
      }
    }
    m_part->setText(shown);
    qDebug().noquote() << QStringLiteral("Formula part: %1").arg(m_part->text());
  } catch (const std::exception&) { m_part->clear(); }
}

void FormulaEditor::filterFunctions(const QString& filter) {
  m_functions->clear();
  if (!m_source.query) return;
  try {
    const QJsonArray functions=m_source.query({{QStringLiteral("query"),QStringLiteral("formula_help")}})
        .value(QStringLiteral("functions")).toArray();
    for (const QJsonValue& value:functions) {
      const QJsonObject function=value.toObject();
      const QString name=function.value(QStringLiteral("name")).toString();
      const QString englishDescription=function.value(QStringLiteral("description")).toString();
      const QString description=mitcad::modelMessage(englishDescription);
      const QString example=function.value(QStringLiteral("example")).toString();
      if (!(name+englishDescription+description+example).contains(filter,Qt::CaseInsensitive)) continue;
      auto* row=new QTreeWidgetItem(m_functions,{name,description,example});
      row->setData(0,Qt::UserRole,name);
      row->setToolTip(0,description+QStringLiteral("\n")+example);
      row->setToolTip(1,description);
      row->setToolTip(2,example);
    }
  } catch (const std::exception&) {}
}

void FormulaEditor::insertFunction(QTreeWidgetItem* item) {
  if (!item) return;
  QTextCursor cursor=m_expression->textCursor();
  cursor.insertText(item->data(0,Qt::UserRole).toString()+QStringLiteral("()"));
  cursor.movePosition(QTextCursor::Left);
  m_expression->setTextCursor(cursor);
  m_expression->setFocus();
}

void FormulaEditor::insertTemplate(int index) {
  static const QStringList templates{QString(),QStringLiteral("FLOOR(length / pitch)"),
      QStringLiteral("length / (count - 1)"),QStringLiteral("EVEN(count)"),QStringLiteral("ODD(count)"),
      QStringLiteral("MROUND(value; step)")};
  if (index==6) { m_min->setFocus(); return; }
  if (index<=0 || index>=templates.size()) return;
  m_expression->textCursor().insertText(templates.at(index));
  m_expression->setFocus();
  qDebug().noquote() << QStringLiteral("Formula template: %1").arg(templates.at(index));
}

void FormulaEditor::indentLet() {
  try {
    const QJsonObject result=help(m_expression->textCursor().position());
    if (result.contains(QStringLiteral("formatted"))) {
      m_expression->setPlainText(result.value(QStringLiteral("formatted")).toString());
    }
  } catch (const std::exception& error) { m_error->setText(mitcad::modelMessage(error.what())); }
}

void FormulaEditor::accept() {
  try {
    const QJsonObject value=help(m_expression->textCursor().position());
    if (value.contains(QStringLiteral("error"))) {
      m_error->setText(value.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString());
      return;
    }
    if (expression().isEmpty()) { m_error->setText(tr("Enter a formula.")); return; }
    QDialog::accept();
  } catch (const std::exception& error) { m_error->setText(mitcad::modelMessage(error.what())); }
}

void FormulaEditor::loadCompletions() {
  try {
    if (m_source.parameters) {
      m_parameters = suggestedParameters(m_source.parameters());
      for (const SuggestedParameter& parameter : m_parameters) {
        if (parameter.name != m_options.own) {
          m_parameterNames << parameter.name;
          m_parameterValues.insert(parameter.name, parameter.text);
        }
      }
    }
    if (m_source.query) {
      const QJsonObject help = m_source.query({{QStringLiteral("query"), QStringLiteral("formula_help")}});
      for (const QJsonValue& value : help.value(QStringLiteral("functions")).toArray()) {
        const QJsonObject function = value.toObject();
        const QString name = function.value(QStringLiteral("name")).toString();
        m_functionNames << name;
        QStringList arguments;
        for (const QJsonValue& argument : function.value(QStringLiteral("arguments")).toArray()) {
          arguments << argument.toString();
        }
        m_functionSignatures.insert(name, tr("function (%1)").arg(arguments.join(QStringLiteral("; "))));
      }
      m_tables = suggestedTables(help.value(QStringLiteral("tables")).toArray());
      for (const QJsonValue& unit : help.value(QStringLiteral("units")).toArray()) {
        m_unitNames << unit.toString();
      }
    }
  } catch (const std::exception&) {
    // A job computes the model: nothing to complete with.
  }
  std::sort(m_parameterNames.begin(), m_parameterNames.end(), naturalLess);
}

void FormulaEditor::hideCompletions() {
  if (m_completions->isVisible()) {
    m_completions->hide();
  }
  m_loggedCompletions.clear();
}

void FormulaEditor::updateCompletions(bool mayOpen) {
  if (m_completing || (!mayOpen && !m_completions->isVisible())) {
    return;
  }
  const QTextCursor cursor = m_expression->textCursor();
  if (cursor.hasSelection()) {
    hideCompletions();
    return;
  }
  const QString text = m_expression->toPlainText();
  const int caret = cursor.position();
  struct Entry {
    Entry(QString inserted, QString what) : insert(std::move(inserted)), about(std::move(what)) {}
    QString insert;
    QString about;
    // A linked parameter's (mitcad#5898): "from Tube_Diameter" beside its
    // name, the whole sentence in its tooltip, its source for the log.
    QString source;
    QString tip;
    QString logged;
  };
  std::vector<Entry> entries;
  QString typed;
  const ColumnFragment column = columnFragmentAt(text, caret);
  if (column.active) {
    if (const SuggestedTable* table = tableNamed(m_tables, column.table)) {
      for (const SuggestedTable::Column& c : matchColumns(*table, column.typed)) {
        entries.push_back({c.name, c.unit.isEmpty() ? tr("no unit") : c.unit}); // the unit box's words
      }
      m_completionStart = column.start;
      m_completionLength = column.length;
      typed = QStringLiteral("%1.%2").arg(table->name, column.typed);
    }
  } else {
    const NameFragment fragment = nameFragmentAt(text, caret);
    if (fragment.active && !fragment.typed.isEmpty()) {
      // Each with what it is (mitcad#2179): a parameter's value in its
      // unit, a function's arguments.
      for (const QString& name : std::as_const(m_parameterNames)) {
        if (name.startsWith(fragment.typed, Qt::CaseInsensitive)) {
          const QString value = m_parameterValues.value(name);
          Entry entry(name, value.isEmpty() ? tr("parameter") : tr("parameter, %1").arg(value));
          // The linked parameter it measures beside the local name, which
          // alone is put in (mitcad#5898).
          if (const SuggestedParameter* parameter = parameterNamed(m_parameters, name)) {
            entry.source = linkedSourceLabel(*parameter);
            entry.tip = linkedSourceSentence(*parameter);
            if (!entry.source.isEmpty()) {
              entry.logged = QStringLiteral("%1 [from %2]").arg(name, linkedSourceName(*parameter));
            }
          }
          entries.push_back(entry);
        }
      }
      for (const SuggestedTable* table : matchTables(m_tables, fragment.typed, false)) {
        if (table->name.startsWith(fragment.typed, Qt::CaseInsensitive)) {
          entries.push_back({table->name + QLatin1Char('.'), tr("table")});
        }
      }
      for (const QString& name : std::as_const(m_functionNames)) {
        if (name.startsWith(fragment.typed, Qt::CaseInsensitive)) {
          entries.push_back({name + QLatin1Char('('), m_functionSignatures.value(name, tr("function"))});
        }
      }
      m_completionStart = fragment.start;
      m_completionLength = fragment.length;
      typed = fragment.typed;
    } else if (unitPlace(text, fragment)) {
      // After a value, the units (mitcad#2179), as written (`mm`, not `MM`).
      for (const QString& unit : std::as_const(m_unitNames)) {
        if (unit.startsWith(fragment.typed)) {
          entries.push_back({unit, tr("unit")});
        }
      }
      m_completionStart = fragment.start;
      m_completionLength = fragment.length;
      typed = fragment.typed;
    }
  }
  // What is typed already first, so that Enter or Tab keeps it (`5 m`
  // stays metres rather than becoming millimetres).
  std::stable_partition(entries.begin(), entries.end(), [&typed](const Entry& entry) {
    return entry.insert == typed;
  });
  // Nothing to offer, or exactly the one name typed already.
  if (entries.empty() ||
      (entries.size() == 1 && entries.front().insert == text.mid(m_completionStart, m_completionLength))) {
    hideCompletions();
    return;
  }
  m_completions->clear();
  QStringList logged;
  int widest = 0;
  for (const Entry& entry : entries) {
    // A linked parameter's source right after its name, two spaces between
    // (mitcad#5898; ui-conventions Lists and trees rule 7), the sentence in
    // its tooltip; only the name is put in. The row's text is the whole
    // line; CompletionRowDelegate draws the source in TextSecondary
    // (mitcad#5966).
    const QString shown = entry.source.isEmpty() ? entry.insert
                                                 : QStringLiteral("%1  %2").arg(entry.insert, entry.source);
    auto* item = new QListWidgetItem(QStringLiteral("%1    %2").arg(shown, entry.about), m_completions);
    item->setData(Qt::UserRole, entry.insert);
    if (!entry.source.isEmpty()) {
      item->setData(kCompletionSourceRole, entry.source);
      item->setData(kCompletionAboutRole, entry.about);
    }
    if (!entry.tip.isEmpty()) {
      item->setToolTip(entry.tip);
    }
    if (!entry.source.isEmpty()) {
      widest = std::max(widest, m_completions->fontMetrics().horizontalAdvance(item->text()));
    }
    logged << (entry.logged.isEmpty() ? entry.insert : entry.logged);
  }
  m_completions->setCurrentRow(0);
  const int rows = std::min(static_cast<int>(entries.size()), 8);
  const int rowHeight = m_completions->fontMetrics().height() + 6;
  // 320 wide, more for a linked parameter's longer row, as far as the
  // editor's width goes (other rows keep 320); a longer row ends in "…".
  const int listWidth = std::clamp(widest + 2 * m_completions->frameWidth() + 16, 320, std::max(320, width() - 16));
  m_completions->setFixedSize(listWidth, rows * rowHeight + 2 * m_completions->frameWidth() + 2);
  QPoint at = m_expression->viewport()->mapTo(this, m_expression->cursorRect(cursor).bottomLeft() + QPoint(0, 2));
  at.setX(std::clamp(at.x(), 0, std::max(0, width() - m_completions->width())));
  if (at.y() + m_completions->height() > height()) {
    at.setY(std::max(0, m_expression->viewport()->mapTo(this, m_expression->cursorRect(cursor).topLeft()).y() -
                            m_completions->height() - 2));
  }
  m_completions->move(at);
  m_completions->show();
  m_completions->raise();
  const QString line =
      QStringLiteral("Formula completions for \"%1\": %2").arg(typed, logged.join(QStringLiteral(", ")));
  if (line != m_loggedCompletions) {
    m_loggedCompletions = line;
    qDebug().noquote() << line;
  }
}

void FormulaEditor::complete(QListWidgetItem* item) {
  if (item == nullptr) {
    return;
  }
  QString insert = item->data(Qt::UserRole).toString();
  // A `(` or `.` that follows the name already is not put in twice: the
  // caret goes past it (`MAX|(` gives `MAX(`, `Scr|.dk` gives `Screws.dk`).
  const QString text = m_expression->toPlainText();
  const int end = m_completionStart + m_completionLength;
  const bool follows = (insert.endsWith(QLatin1Char('(')) || insert.endsWith(QLatin1Char('.'))) &&
                       end < text.size() && text.at(end) == insert.back();
  if (follows) {
    insert.chop(1);
  }
  QTextCursor cursor = m_expression->textCursor();
  cursor.setPosition(m_completionStart);
  cursor.setPosition(end, QTextCursor::KeepAnchor);
  m_completing = true;
  cursor.insertText(insert);
  if (follows) {
    cursor.movePosition(QTextCursor::NextCharacter);
  }
  m_expression->setTextCursor(cursor);
  m_completing = false;
  hideCompletions();
  qDebug().noquote() << QStringLiteral("Formula completion inserted %1: %2").arg(insert, m_expression->toPlainText());
  // After a table's `Screws.`, its columns.
  updateCompletions(true);
}

bool FormulaEditor::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_expression && event->type() == QEvent::KeyPress) {
    const auto* key = static_cast<QKeyEvent*>(event);
    // Ctrl+Enter is OK: Enter is the multiline text's own.
    if ((key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter) &&
        key->modifiers().testFlag(Qt::ControlModifier)) {
      hideCompletions();
      accept();
      return true;
    }
    // What the key does to the text, for the list (cleared once it is
    // handled): typed text may open it, an erase only updates it.
    const QString typed = key->text();
    const bool command = (key->modifiers() & (Qt::ControlModifier | Qt::MetaModifier | Qt::AltModifier)) != 0;
    if (!command && !typed.isEmpty() && typed.at(0).isPrint()) {
      m_typing = 1;
    } else if (key->key() == Qt::Key_Backspace || key->key() == Qt::Key_Delete) {
      m_typing = 2;
    }
    if (m_typing != 0) {
      QTimer::singleShot(0, this, [this] { m_typing = 0; });
    }
  }
  if (watched == m_expression && m_completions != nullptr && m_completions->isVisible()) {
    if (event->type() == QEvent::ShortcutOverride) {
      const int key = static_cast<QKeyEvent*>(event)->key();
      if (key == Qt::Key_Escape || key == Qt::Key_Return || key == Qt::Key_Enter || key == Qt::Key_Tab) {
        event->accept();
        return true;
      }
    } else if (event->type() == QEvent::KeyPress) {
      const auto* key = static_cast<QKeyEvent*>(event);
      const int count = m_completions->count();
      switch (key->key()) {
      case Qt::Key_Up:
        m_completions->setCurrentRow(std::max(0, m_completions->currentRow() - 1));
        return true;
      case Qt::Key_Down:
        m_completions->setCurrentRow(std::min(count - 1, m_completions->currentRow() + 1));
        return true;
      case Qt::Key_Return:
      case Qt::Key_Enter:
      case Qt::Key_Tab:
        complete(m_completions->currentItem());
        return true;
      case Qt::Key_Escape:
        hideCompletions();
        qDebug().noquote() << QStringLiteral("Formula completions closed (Esc)");
        return true;
      default:
        break;
      }
    } else if (event->type() == QEvent::FocusOut) {
      hideCompletions();
    }
  }
  return QDialog::eventFilter(watched, event);
}

} // namespace mitcad
