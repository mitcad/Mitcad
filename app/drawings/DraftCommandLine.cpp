// SPDX-License-Identifier: MIT
#include "drawings/DraftCommandLine.hpp"

#include <QAbstractItemView>
#include <QCompleter>
#include <QDebug>
#include <QEvent>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QSizePolicy>
#include <QStringListModel>
#include <QToolButton>
#include <QVBoxLayout>

#include "drawings/DraftTypedKey.hpp"
#include "framework/Icons.hpp"
#include "framework/UiSizes.hpp"

namespace mitcad {

namespace {

const QString kOptionScheme = QStringLiteral("option:");

QJsonArray pointJson(QPointF p) {
  return QJsonArray{p.x(), p.y()};
}

} // namespace

DraftCommandLine::DraftCommandLine(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("draft_command_line"));
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(0, 0, 0, 0);
  layout->setSpacing(2);

  prompt_ = new QLabel(this);
  prompt_->setObjectName(QStringLiteral("draft_command_prompt"));
  prompt_->setTextFormat(Qt::RichText);
  prompt_->setTextInteractionFlags(Qt::LinksAccessibleByMouse | Qt::LinksAccessibleByKeyboard);
  prompt_->setWordWrap(true);
  prompt_->hide();
  connect(prompt_, &QLabel::linkActivated, this, &DraftCommandLine::takeOption);
  layout->addWidget(prompt_);

  message_ = new QLabel(this);
  message_->setObjectName(QStringLiteral("draft_command_message"));
  message_->setTextFormat(Qt::PlainText);
  message_->setWordWrap(true);
  message_->hide();
  layout->addWidget(message_);
  // A line each, the prompt's and the message's (their room kept once a
  // command has asked: showResponse).
  for (QLabel* line : {prompt_, message_}) {
    line->setMinimumHeight(line->fontMetrics().lineSpacing());
  }

  field_ = new QLineEdit(this);
  field_->setObjectName(QStringLiteral("draft_command_field"));
  field_->installEventFilter(this);
  completions_ = new QStringListModel(this);
  completer_ = new QCompleter(completions_, this);
  completer_->setCaseSensitivity(Qt::CaseInsensitive);
  completer_->setCompletionMode(QCompleter::PopupCompletion);
  field_->setCompleter(completer_);
  connect(field_, &QLineEdit::returnPressed, this, &DraftCommandLine::submit);
  auto* row = new QHBoxLayout;
  row->setContentsMargins(0, 0, 0, 0);
  row->setSpacing(4);
  row->addWidget(field_, 1);
  // The command history's button (mitcad#5239): as high as the field, which
  // it makes no higher while its icon fits, and without the keys, as the
  // snap toggles under the line.
  historyButton_ = new QToolButton(this);
  historyButton_->setObjectName(QStringLiteral("draft_command_history_button"));
  historyButton_->setIcon(themeIcon(QStringLiteral("version-history")));
  historyButton_->setIconSize(uiIconSize(16, 16));
  historyButton_->setToolButtonStyle(Qt::ToolButtonIconOnly);
  historyButton_->setAutoRaise(true);
  historyButton_->setCheckable(true);
  historyButton_->setFocusPolicy(Qt::NoFocus);
  historyButton_->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Ignored);
  historyButton_->setMinimumHeight(uiIconSize(16) + 4);
  historyButton_->setAccessibleName(tr("Command History"));
  // The key as the system writes it.
  historyButton_->setToolTip(tr("Shows or hides the command history: this session's prompts and answers (%1)")
                                 .arg(QKeySequence(Qt::Key_F2).toString(QKeySequence::NativeText)));
  row->addWidget(historyButton_);
  layout->addLayout(row);
}

void DraftCommandLine::setBackend(Backend backend) {
  backend_ = std::move(backend);
}

void DraftCommandLine::setWaits(Waits waits) {
  waits_ = std::move(waits);
}

void DraftCommandLine::setHistoryKeys(HistoryKeys keys) {
  historyKeys_ = std::move(keys);
}

void DraftCommandLine::setCommandNames(const QStringList& names) {
  commandNames_ = names;
  updateCompletion();
}

void DraftCommandLine::setPointer(std::optional<QPointF> pointer) {
  pointer_ = pointer;
}

void DraftCommandLine::givePoint(QPointF at) {
  send(QJsonObject{{QStringLiteral("input"), QStringLiteral("point")}, {QStringLiteral("at"), pointJson(at)}});
}

void DraftCommandLine::giveSelection(const QStringList& handles) {
  send(QJsonObject{{QStringLiteral("input"), QStringLiteral("selection")},
                   {QStringLiteral("handles"), QJsonArray::fromStringList(handles)}});
}

void DraftCommandLine::givePick(const QString& handle, QPointF at) {
  send(QJsonObject{{QStringLiteral("input"), QStringLiteral("pick")},
                   {QStringLiteral("handle"), handle},
                   {QStringLiteral("at"), pointJson(at)}});
}

void DraftCommandLine::giveText(const QString& text) {
  send(QJsonObject{{QStringLiteral("input"), QStringLiteral("text")}, {QStringLiteral("text"), text}});
}

void DraftCommandLine::cancel() {
  field_->clear();
  send(QJsonObject{{QStringLiteral("input"), QStringLiteral("cancel")}});
}

bool DraftCommandLine::askErase() {
  if (!command_.isEmpty() || !field_->text().isEmpty()) {
    return false;
  }
  emit eraseAsked();
  return true;
}

QStringList DraftCommandLine::optionIds() const {
  QStringList ids;
  for (const auto& option : options_) {
    ids << option.first;
  }
  return ids;
}

QString DraftCommandLine::message() const {
  return message_->isHidden() ? QString() : message_->text();
}

void DraftCommandLine::send(const QJsonObject& input) {
  if (!backend_) {
    return;
  }
  if (waits_ && waits_([this, input] { answer(input); })) {
    return;
  }
  answer(input);
}

void DraftCommandLine::answer(const QJsonObject& input) {
  // The app's own commands on the line (Plot to Sheet, Linked Leader, …)
  // and an input the model refused bring no history lines: theirs are
  // written here (mitcad#5239), so that the history shown leaves out
  // nothing that was typed.
  const QString asked = askedLine(input);
  QJsonObject response = backend_(input);
  if (!response.contains(QStringLiteral("history"))) {
    QJsonArray lines{asked};
    const QString said = response.value(QStringLiteral("message")).toString();
    if (!said.isEmpty()) {
      lines.append(said);
    }
    response.insert(QStringLiteral("history"), lines);
  }
  showResponse(response);
}

QString DraftCommandLine::askedLine(const QJsonObject& input) const {
  const QString kind = input.value(QStringLiteral("input")).toString();
  QString answer;
  if (kind == QLatin1String("text")) {
    answer = input.value(QStringLiteral("text")).toString().simplified();
  } else if (kind == QLatin1String("point") || kind == QLatin1String("pick")) {
    const QJsonArray at = input.value(QStringLiteral("at")).toArray();
    answer = QStringLiteral("%1,%2").arg(at.at(0).toDouble()).arg(at.at(1).toDouble());
  } else if (kind == QLatin1String("selection")) {
    answer = QStringLiteral("%1 selected").arg(input.value(QStringLiteral("handles")).toArray().size());
  } else if (kind == QLatin1String("option")) {
    answer = input.value(QStringLiteral("id")).toString();
    for (const auto& option : options_) {
      if (option.first == answer) {
        answer = option.second;
        break;
      }
    }
  } else if (kind == QLatin1String("cancel")) {
    answer = QStringLiteral("*Cancel*");
  } else if (kind == QLatin1String("back")) {
    answer = QStringLiteral("*Back*");
  }
  QString head = QStringLiteral("Command");
  if (!command_.isEmpty() && !promptText_.isEmpty()) {
    head = promptText_;
    if (!options_.isEmpty()) {
      QStringList names;
      for (const auto& option : options_) {
        names << option.second;
      }
      head += QStringLiteral(" [%1]").arg(names.join(QLatin1Char('/')));
    }
    if (!default_.isEmpty()) {
      head += QStringLiteral(" <%1>").arg(default_);
    }
  }
  return answer.isEmpty() ? head + QLatin1Char(':') : QStringLiteral("%1: %2").arg(head, answer);
}

void DraftCommandLine::submit() {
  const QString text = field_->text();
  QJsonObject input{{QStringLiteral("input"), QStringLiteral("text")}, {QStringLiteral("text"), text}};
  if (pointer_) {
    input.insert(QStringLiteral("cursor"), pointJson(*pointer_));
  }
  // The input history (mitcad#5228): what was typed, once when typed
  // again at once; Up starts from the newest again.
  if (!text.trimmed().isEmpty() && (typed_.isEmpty() || typed_.constLast() != text)) {
    typed_.append(text);
    while (typed_.size() > kHistoryLines) {
      typed_.removeFirst();
    }
  }
  recalled_ = -1;
  editing_.clear();
  field_->clear();
  send(input);
}

void DraftCommandLine::recall(bool older) {
  if (typed_.isEmpty()) {
    return;
  }
  if (older) {
    if (recalled_ < 0) {
      // What was being typed comes back after the newest input.
      editing_ = field_->text();
      recalled_ = static_cast<int>(typed_.size()) - 1;
    } else if (recalled_ > 0) {
      --recalled_;
    }
  } else {
    if (recalled_ < 0) {
      return;
    }
    if (++recalled_ >= typed_.size()) {
      recalled_ = -1;
      field_->setText(editing_);
      return;
    }
  }
  field_->setText(typed_.at(recalled_));
  // For the UI tests: what Up or Down brought back.
  qDebug().noquote() << QStringLiteral("Drafting input recalled: %1").arg(field_->text());
}

void DraftCommandLine::takeHistory(const QJsonObject& response) {
  QStringList lines;
  for (const QJsonValue& line : response.value(QStringLiteral("history")).toArray()) {
    lines.append(line.toString());
  }
  history_ += lines;
  while (history_.size() > kHistoryLines) {
    history_.removeFirst();
  }
  if (!lines.isEmpty()) {
    emit historyAdded(lines);
  }
  // What U, Undo or Redo typed asks of the undo stack (mitcad#5228).
  const QJsonObject request = response.value(QStringLiteral("undo_request")).toObject();
  const QString action = request.value(QStringLiteral("action")).toString();
  if (action == QLatin1String("undo")) {
    const int steps = request.value(QStringLiteral("steps")).toInt();
    if (steps > 0) {
      emit undoAsked(steps);
    }
  } else if (action == QLatin1String("redo")) {
    emit redoAsked();
  }
}

void DraftCommandLine::takeOption(const QString& link) {
  if (!link.startsWith(kOptionScheme)) {
    return;
  }
  send(QJsonObject{{QStringLiteral("input"), QStringLiteral("option")},
                   {QStringLiteral("id"), link.mid(kOptionScheme.size())}});
}

void DraftCommandLine::showResponse(const QJsonObject& response) {
  command_ = response.value(QStringLiteral("command")).toString();
  const QJsonObject prompt = response.value(QStringLiteral("prompt")).toObject();
  promptText_ = prompt.value(QStringLiteral("prompt")).toString();
  default_ = prompt.value(QStringLiteral("default")).toString();
  ask_ = prompt.value(QStringLiteral("ask")).toString();
  pickTypes_.clear();
  for (const QJsonValue& type : prompt.value(QStringLiteral("types")).toArray()) {
    pickTypes_ << type.toString();
  }
  options_.clear();
  const QJsonArray options = prompt.value(QStringLiteral("options")).toArray();
  for (const QJsonValue& value : options) {
    const QJsonObject option = value.toObject();
    options_.append(qMakePair(option.value(QStringLiteral("id")).toString(),
                              option.value(QStringLiteral("name")).toString()));
  }
  const QString refusal = response.value(QStringLiteral("message")).toString();
  // While its lines keep no room (before the first command has asked) the
  // strip's height changes with them: the drawing area above it is told
  // first, so that the drawing stays where it is as the area's bottom
  // edge moves (mitcad#5381; the first command no longer moves it).
  if (!prompt_->sizePolicy().retainSizeWhenHidden()) {
    const bool promptShown = !command_.isEmpty() && !promptText_.isEmpty();
    if (promptShown == prompt_->isHidden() || refusal.isEmpty() != message_->isHidden()) {
      emit stripResizing();
    }
    // Once a command has asked, the prompt's and the message's lines keep
    // their room while empty: the strip, and the drawing area above it, do
    // not change height as commands ask and answer (UI conventions, the
    // command line's strip; mitcad#5347: the drawing jumped by a line or
    // two). Before that the strip is the field alone. Both keep it before
    // the prompt shows, so that the strip takes its lines in one step.
    if (promptShown) {
      for (QLabel* line : {prompt_, message_}) {
        QSizePolicy policy = line->sizePolicy();
        policy.setRetainSizeWhenHidden(true);
        line->setSizePolicy(policy);
      }
    }
  }
  showPrompt();

  message_->setText(refusal);
  message_->setVisible(!refusal.isEmpty());
  updateCompletion();
  emit responded(response);
  takeHistory(response);
}

int DraftCommandLine::roomAhead() const {
  if (prompt_->sizePolicy().retainSizeWhenHidden()) {
    return 0;
  }
  const int spacing = layout() != nullptr ? layout()->spacing() : 0;
  int room = 0;
  for (const QLabel* line : {prompt_, message_}) {
    if (line->isHidden()) {
      room += line->minimumHeight() + spacing;
    }
  }
  return room;
}

void DraftCommandLine::showSelectedCount(int count) {
  // A selection prompt's default is how many are selected (mitcad#4739).
  if (command_.isEmpty() || ask_ != QLatin1String("selection")) {
    return;
  }
  default_ = count > 0 ? QString::number(count) : QString();
  showPrompt();
}

void DraftCommandLine::showPrompt() {
  QString rich = promptText_.toHtmlEscaped();
  // The default Enter takes, in <…> after the prompt.
  if (!default_.isEmpty()) {
    rich += QStringLiteral(" &lt;%1&gt;").arg(default_.toHtmlEscaped());
  }
  for (const auto& option : options_) {
    rich += QStringLiteral(" &nbsp;<a href=\"%1%2\">%3</a>")
                .arg(kOptionScheme, option.first.toHtmlEscaped(), option.second.toHtmlEscaped());
  }
  prompt_->setText(rich);
  prompt_->setVisible(!command_.isEmpty() && !promptText_.isEmpty());
  field_->setPlaceholderText(default_);
}

void DraftCommandLine::updateCompletion() {
  if (command_.isEmpty()) {
    completions_->setStringList(commandNames_);
    return;
  }
  QStringList names;
  for (const auto& option : options_) {
    names << option.second;
  }
  completions_->setStringList(names);
}

DraftCommandLine::HistoryKey DraftCommandLine::historyKey(const QKeyEvent* key) const {
  const int code = key->key();
  // A typed character is the line's (mitcad#5739), and Delete and Backspace
  // have their own rules here, whatever they are bound to.
  if (code == 0 || code == Qt::Key_unknown || code == Qt::Key_Shift || code == Qt::Key_Control ||
      code == Qt::Key_Alt || code == Qt::Key_Meta || drawings::isDraftTypedKey(key->modifiers(), key->text())) {
    return HistoryKey::None;
  }
  Qt::KeyboardModifiers modifiers = key->modifiers();
  modifiers.setFlag(Qt::KeypadModifier, false);
  if (modifiers == Qt::NoModifier && (code == Qt::Key_Delete || code == Qt::Key_Backspace)) {
    return HistoryKey::None;
  }
  if (historyKeys_) {
    const QKeySequence pressed(QKeyCombination(modifiers, static_cast<Qt::Key>(code)));
    if (historyKeys_(true).contains(pressed)) {
      return HistoryKey::Undo;
    }
    if (historyKeys_(false).contains(pressed)) {
      return HistoryKey::Redo;
    }
  }
  // The keys a text field takes for its own text, also where the window has
  // them for another command: an empty field has no use for them.
  if (key->matches(QKeySequence::Undo)) {
    return HistoryKey::Undo;
  }
  if (key->matches(QKeySequence::Redo)) {
    return HistoryKey::Redo;
  }
  return HistoryKey::None;
}

bool DraftCommandLine::eventFilter(QObject* watched, QEvent* event) {
  // Undo and Redo (mitcad#6791). The drawing area gives the field the focus
  // with the Ctrl of Ctrl+Z already. With nothing typed the key and its
  // shortcut offer are left alone, which the field would take for its own
  // text (and bring back the command typed last): the window's Undo or Redo
  // runs. With text in the field the key edits it.
  if (watched == field_ && (event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress)) {
    const HistoryKey step = historyKey(static_cast<QKeyEvent*>(event));
    if (step != HistoryKey::None) {
      if (field_->text().isEmpty()) {
        event->ignore();
        return true;
      }
      event->accept();
      if (event->type() == QEvent::KeyPress) {
        if (step == HistoryKey::Undo) {
          field_->undo();
        } else {
          field_->redo();
        }
      }
      return true;
    }
  }
  if (watched == field_ && event->type() == QEvent::KeyPress) {
    const auto* key = static_cast<QKeyEvent*>(event);
    // The popup of the completer takes its own keys first.
    const bool popup = completer_->popup() != nullptr && completer_->popup()->isVisible();
    if (key->key() == Qt::Key_Escape && !popup) {
      cancel();
      return true;
    }
    // Space is Enter, but where a text is asked (a text's words have
    // spaces).
    if (key->key() == Qt::Key_Space && key->modifiers() == Qt::NoModifier &&
        ask_ != QStringLiteral("text")) {
      // At Add Symbol's insertion point an empty Space turns the symbol a
      // quarter (mitcad#6225); Enter ends the command.
      if (command_ == QStringLiteral("symbol") && ask_ == QStringLiteral("point") && field_->text().isEmpty()) {
        send(QJsonObject{{QStringLiteral("input"), QStringLiteral("option")},
                         {QStringLiteral("id"), QStringLiteral("turn")}});
        return true;
      }
      if (popup) {
        completer_->popup()->hide();
      }
      submit();
      return true;
    }
    // Backspace in an empty field takes back the last value given; with
    // text it edits the text.
    if (key->key() == Qt::Key_Backspace && field_->text().isEmpty() && !command_.isEmpty()) {
      send(QJsonObject{{QStringLiteral("input"), QStringLiteral("back")}});
      return true;
    }
    // Delete, and Backspace with no command running, in an empty field: the
    // selection's (mitcad#6791). With text they edit the text; Delete does
    // nothing while a command runs.
    if ((key->key() == Qt::Key_Delete || key->key() == Qt::Key_Backspace) &&
        (key->modifiers() | Qt::KeypadModifier) == Qt::KeyboardModifiers(Qt::KeypadModifier) && askErase()) {
      return true;
    }
    // Up and Down step through what was typed (mitcad#5228), but in the
    // completer's open list, which takes them.
    if ((key->key() == Qt::Key_Up || key->key() == Qt::Key_Down) && !popup &&
        (key->modifiers() | Qt::KeypadModifier) == Qt::KeyboardModifiers(Qt::KeypadModifier)) {
      recall(key->key() == Qt::Key_Up);
      return true;
    }
  }
  return QWidget::eventFilter(watched, event);
}

} // namespace mitcad
