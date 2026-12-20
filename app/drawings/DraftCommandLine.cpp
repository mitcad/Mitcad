// SPDX-License-Identifier: MIT
#include "drawings/DraftCommandLine.hpp"

#include <QAbstractItemView>
#include <QCompleter>
#include <QDebug>
#include <QEvent>
#include <QJsonArray>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QSizePolicy>
#include <QStringListModel>
#include <QVBoxLayout>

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
  layout->addWidget(field_);
}

void DraftCommandLine::setBackend(Backend backend) {
  backend_ = std::move(backend);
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
  showResponse(backend_(input));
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
  for (const QJsonValue& line : response.value(QStringLiteral("history")).toArray()) {
    history_.append(line.toString());
  }
  while (history_.size() > kHistoryLines) {
    history_.removeFirst();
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
  showPrompt();

  const QString refusal = response.value(QStringLiteral("message")).toString();
  message_->setText(refusal);
  message_->setVisible(!refusal.isEmpty());
  // Once a command has asked, the prompt's and the message's lines keep
  // their room while empty: the strip, and the drawing area above it, do
  // not change height as commands ask and answer (UI conventions, the
  // command line's strip; mitcad#5347: the drawing jumped by a line or
  // two). Before that the strip is the field alone.
  if (!prompt_->isHidden() && !prompt_->sizePolicy().retainSizeWhenHidden()) {
    for (QLabel* line : {prompt_, message_}) {
      QSizePolicy policy = line->sizePolicy();
      policy.setRetainSizeWhenHidden(true);
      line->setSizePolicy(policy);
    }
  }
  updateCompletion();
  emit responded(response);
  takeHistory(response);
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

bool DraftCommandLine::eventFilter(QObject* watched, QEvent* event) {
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
