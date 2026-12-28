// SPDX-License-Identifier: MIT
// Comments (mitcad#1119; app/COMMANDS.md "Comments"): notes pinned to a
// face, an edge, a body, a point, a feature, a sketch, a parameter or the
// whole design (mitcad#2010) that point an AI agent at the right place.
// Add Comment (Shift+N, the Inspect group, the view's context menu) picks
// the target in its panel, or takes Whole Design, and the text there; the
// browser's (its root row: the whole design), the timeline's and Edit
// Parameters' menus ask for the text of a comment on their row
// (addCommentOn). After
// every refresh the model's `comments` query gives the numbered pins in the
// view (view/CommentPinOverlay) and the rows of the Comments panel
// (view/CommentsWindow), whose Resolve, Reopen, Reply…, Edit… (a comment's
// or a reply's text and images, mitcad#3549), Delete and Retarget, and the
// image viewer's Remove Image, run the model's comment commands, each one
// undo step outside a panel's undo range as an annotation's
// (runVisibilityCommands). Add
// Comment's panel, Add Comment… and Reply… attach images (mitcad#2011): a
// file, or a capture of the view marked up (view/CommentImages); the
// panel's details show them as thumbnails, read with the
// `comment_attachment` query. Add Comment's OK and Share with AI
// (mitcad#7113) also approves what it added for the AI assistants.
#include "MainWindow.hpp"
#include "framework/ModelMessages.hpp"
#include "framework/ShortcutBindings.hpp"

#include <array>
#include <exception>
#include <optional>
#include <utility>
#include <vector>

#include <QAction>
#include <QByteArray>
#include <QCryptographicHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QKeySequence>
#include <QPainter>
#include <QStringList>
#include <QtLogging>

#include "OcctViewer.hpp"
#include "browser/BrowserController.hpp"
#include "framework/Command.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/DesignWindows.hpp"
#include "framework/Dialogs.hpp"
#include "framework/IdleCall.hpp"
#include "platform/NativeDialogs.hpp"
#include "view/CommentImages.hpp"
#include "view/CommentPinOverlay.hpp"
#include "view/Comments.hpp"
#include "view/CommentsWindow.hpp"
#include "view/VersionWatermark.hpp"
#include "view/ViewReveal.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

// What Add Comment's target takes in the view: a body's faces, edges,
// vertices and the body, a shown sketch's curves and points, and the
// construction planes, axes and points (the features that make them).
constexpr SelectFilter kCommentTargets = SelectKind::Face | SelectKind::Edge | SelectKind::Vertex | SelectKind::Body |
                                         SelectKind::SketchCurve | SelectKind::SketchPoint | SelectKind::Plane |
                                         SelectKind::Axis | SelectKind::Point;

bool onBody(const SelectionItem& item) {
  return item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex ||
         item.kind == SelectKind::Body;
}

QString compactJson(const QJsonObject& object) {
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

// A command as the log shows it: an image's data as its size, not its
// bytes (mitcad#2011).
QString loggedCommand(QJsonObject command) {
  QJsonArray attachments = command.value(QStringLiteral("attachments")).toArray();
  if (attachments.isEmpty()) {
    return compactJson(command);
  }
  for (qsizetype i = 0; i < attachments.size(); ++i) {
    QJsonObject image = attachments.at(i).toObject();
    image.insert(QStringLiteral("data"),
                 QStringLiteral("<%1 base64 characters>").arg(image.value(QStringLiteral("data")).toString().size()));
    attachments.replace(i, image);
  }
  command.insert(QStringLiteral("attachments"), attachments);
  return compactJson(command);
}

// The command with its images, when it has any.
QJsonObject withImages(QJsonObject command, const QVector<CommentImageFile>& images) {
  if (!images.isEmpty()) {
    command.insert(QStringLiteral("attachments"), commentAttachmentsJson(images));
  }
  return command;
}

QJsonObject clickedItem(const SelectionItem& item) {
  QJsonObject clicked{{QStringLiteral("owner"), item.owner},
                      {QStringLiteral("name"), item.name},
                      {QStringLiteral("occurrence"), item.occurrence}};
  if (item.at) {
    QJsonArray at;
    at.append((*item.at)[0]);
    at.append((*item.at)[1]);
    at.append((*item.at)[2]);
    clicked.insert(QStringLiteral("at"), at);
  }
  return clicked;
}

} // namespace

CommandDef MainWindow::commentTargetCommand(bool retarget) {
  CommandDef def;
  def.id = retarget ? QStringLiteral("comment.retarget") : QStringLiteral("comment.add");
  def.name = retarget ? tr("Retarget Comment") : tr("Add Comment");
  def.icon = QStringLiteral("comment");
  def.keywords = {QStringLiteral("comment"), QStringLiteral("note"),  QStringLiteral("agent"),
                  QStringLiteral("ai"),      QStringLiteral("claude"), QStringLiteral("assistant"),
                  QStringLiteral("pin"),     QStringLiteral("review"), QStringLiteral("markup")};
  if (retarget) {
    // Started by the Comments panel's Retarget for the comment chosen
    // there; nothing to do without one.
    def.tooltip = tr("Pins the chosen comment to another face, edge, body or point");
    def.enabled = [this] { return !m_commentRetarget.isEmpty(); };
  } else {
    def.tooltip = tr("Pins a note for an AI agent to a face, edge, body, point or the whole design");
    def.shortcut = QKeySequence(Qt::SHIFT | Qt::Key_N);
  }
  // One model command: its undo step is the model's ("Add Comment C1",
  // "Retarget C1").
  def.modelCommand = true;
  def.inputs = {
      selectionInput(QStringLiteral("target"), tr("On"), kCommentTargets, 1, 1)
          .withAccepts([](const SelectionItem& item) {
            // The origin's datums are no feature of the design.
            return onBody(item) || item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint ||
                   commentTargetOf(item, QString(), false).has_value();
          })
          .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext&) {
            // Where the click hit it, for At the Point Clicked.
            state.setObject(QStringLiteral("clicked"), clickedItem(item));
          })
          .withTooltip(tr("A face, edge, vertex, body, sketch curve or point, or construction geometry")),
      checkInput(QStringLiteral("at_point"), tr("At the Point Clicked"))
          .withTooltip(tr("Pins it to the point clicked, not to the whole face or edge")),
  };
  if (!retarget) {
    // The whole design (mitcad#2010): On and At the Point Clicked hidden,
    // nothing to pick, so that an empty design takes a comment too.
    const auto notWhole = [](const CommandState& state) { return !state.checked(QStringLiteral("whole_design")); };
    def.inputs[0].withVisible(notWhole);
    def.inputs[1].withVisible(notWhole);
    def.inputs.prepend(checkInput(QStringLiteral("whole_design"), tr("Whole Design"))
                           .withTooltip(tr("A comment on the design as a whole, with nothing to pick")));
    def.inputs.append(textInput(QStringLiteral("text"), tr("Comment"))
                          .withTooltip(tr("What should change there, for the agent to read"))
                          .withPrivateFromAgents());
    // Its images (mitcad#2011): a file, or a capture of the view marked
    // up; listed by name. The text and the names reach an agent only as the
    // comment's, once approved, never from the panel (mitcad#6274).
    def.inputs.append(noteInput(
        QStringLiteral("images"),
        [this](const CommandState&) {
          InputNote note;
          QStringList names;
          for (const CommentImageFile& image : std::as_const(m_commentImages)) {
            names << image.name;
          }
          if (!names.isEmpty()) {
            note.text = tr("%n image(s): %1", nullptr, static_cast<int>(names.size()))
                            .arg(names.join(QStringLiteral(", ")));
          }
          note.actions = {tr("Attach Image…"), tr("Capture and Annotate…")};
          if (!names.isEmpty()) {
            note.actions << tr("Remove Images");
          }
          return note;
        },
        [this](int action, const CommandState&, const CommandContext&) {
          afterEventWhenIdle(*this, this, [this, action] {
            if (action == 2) {
              m_commentImages.clear();
              qDebug().noquote() << QStringLiteral("Add Comment images: none");
            } else {
              const std::optional<CommentImageFile> image =
                  action == 0 ? chooseCommentImage(this) : captureCommentImage(this);
              if (!image) {
                return;
              }
              m_commentImages.append(*image);
              qDebug().noquote() << QStringLiteral("Add Comment image: %1, %2 x %3")
                                        .arg(logname::file(image->name))
                                        .arg(image->width)
                                        .arg(image->height);
            }
            commandInputsChanged();
          });
        },
        tr("Images")).withPrivateFromAgents());
    def.init = [this](CommandState&, const CommandContext&) { m_commentImages.clear(); };
    // The user's own words approved for the AI assistants as they are added
    // (mitcad#7113), as with the check box of the comment dialogs. OK adds
    // the comment as before: it waits for the review.
    def.okThen.label = tr("OK and Share with AI");
    def.okThen.tooltip = tr("Lets the AI assistants on this computer read this comment and its images");
    def.okThen.keys = shareCommentKeys();
    def.okThen.changedHint =
        tr("An AI assistant just changed this panel. Look at the comment, then press the button again.");
    def.okThen.agentRefusal =
        QStringLiteral("is for the user alone: only the user reviews and approves what AI assistants may read. OK "
                       "adds the comment, which then waits for the user's review.");
    def.okThen.done = [this](const QJsonObject& command, const QJsonObject& answer) {
      shareAddedComment(command, answer);
    };
  }
  def.build = [this, retarget](const CommandState& state, const CommandContext&) -> Built {
    if (!retarget && state.checked(QStringLiteral("whole_design"))) {
      const QString text = state.text(QStringLiteral("text")).trimmed();
      if (text.isEmpty()) {
        // Nothing written yet: a hint, no failure (mitcad#7113).
        return Built::asking(tr("Write the comment: what should change in the design."), QStringLiteral("text"));
      }
      QJsonArray commands;
      commands.append(withImages({{QStringLiteral("cmd"), QStringLiteral("add_comment")},
                                  {QStringLiteral("text"), text},
                                  {QStringLiteral("target"), QJsonObject{{QStringLiteral("design"), true}}},
                                  {QStringLiteral("author"), QStringLiteral("user")}},
                                 m_commentImages));
      return Built::of({{QStringLiteral("commands"), commands}});
    }
    const Selection& picks = state.items(QStringLiteral("target"));
    if (picks.isEmpty()) {
      return Built::failure(tr("Pick what the comment is about: a face, an edge, a body or a point."),
                            QStringLiteral("target"));
    }
    SelectionItem item = picks.first();
    if (!item.at) {
      // A pick's place is not part of it: the click's, kept by onPick.
      const QJsonObject clicked = state.object(QStringLiteral("clicked"));
      const QJsonArray at = clicked.value(QStringLiteral("at")).toArray();
      if (at.size() == 3 && clicked.value(QStringLiteral("owner")).toString() == item.owner &&
          clicked.value(QStringLiteral("name")).toString() == item.name &&
          clicked.value(QStringLiteral("occurrence")).toString() == item.occurrence) {
        item.at = std::array<double, 3>{at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
      }
    }
    const QString component = onBody(item) ? m_snapshot.bodies.value(item.owner).component : QString();
    QString why;
    const std::optional<QJsonObject> target =
        commentTargetOf(item, component, state.checked(QStringLiteral("at_point")), &why);
    if (!target) {
      return Built::failure(why, QStringLiteral("target"));
    }
    QJsonObject command;
    if (retarget) {
      if (m_commentRetarget.isEmpty()) {
        return Built::failure(tr("Choose the comment to retarget in the Comments panel."));
      }
      command = {{QStringLiteral("cmd"), QStringLiteral("retarget_comment")},
                 {QStringLiteral("id"), m_commentRetarget},
                 {QStringLiteral("target"), *target}};
    } else {
      const QString text = state.text(QStringLiteral("text")).trimmed();
      if (text.isEmpty()) {
        return Built::asking(tr("Write the comment: what should change there."), QStringLiteral("text"));
      }
      command = withImages({{QStringLiteral("cmd"), QStringLiteral("add_comment")},
                            {QStringLiteral("text"), text},
                            {QStringLiteral("target"), *target},
                            {QStringLiteral("author"), QStringLiteral("user")}},
                           m_commentImages);
    }
    QJsonArray commands;
    commands.append(command);
    return Built::of({{QStringLiteral("commands"), commands}});
  };
  def.describe = [this, retarget](const CommandState& state, const CommandContext&) {
    const QString images =
        retarget || m_commentImages.isEmpty() ? QString() : QStringLiteral(" with %1 image(s)").arg(m_commentImages.size());
    if (!retarget && state.checked(QStringLiteral("whole_design"))) {
      return QStringLiteral("Comment added on the whole design%1").arg(images);
    }
    const Selection& picks = state.items(QStringLiteral("target"));
    return QStringLiteral("Comment %1 on %2%3%4")
        .arg(retarget ? QStringLiteral("retargeted") : QStringLiteral("added"),
             picks.isEmpty() ? QStringLiteral("nothing") : picks.first().logDescription(),
             state.checked(QStringLiteral("at_point")) ? QStringLiteral(" at the point clicked") : QString(), images);
  };
  return def;
}

void MainWindow::registerCommentCommands() {
  // Add Comment in the Inspect group, after Center of Mass (the view's
  // context menu offers it with Measure for a face, an edge, a body or a
  // point); Retarget Comment for the Comments panel.
  m_registry->add(commentTargetCommand(false));
  m_registry->add(commentTargetCommand(true));

  // View › Comments…: the Comments panel.
  CommandDef comments;
  comments.id = QStringLiteral("view.comments");
  comments.name = tr("Comments…");
  comments.icon = QStringLiteral("comment");
  comments.tooltip = tr("Lists the comments for AI agents: resolve, reopen, reply to and delete them");
  comments.kind = CommandDef::Kind::Action;
  comments.mode = CommandDef::Mode::Any;
  comments.duringCommands = true;
  comments.keywords = {QStringLiteral("comments"), QStringLiteral("notes"), QStringLiteral("agent"),
                       QStringLiteral("ai"),       QStringLiteral("review"), QStringLiteral("resolve")};
  comments.run = [this] { openComments(); };
  m_registry->add(comments);

  // View › Comment Pins and the navigation bar's button: all pins shown or
  // hidden (this computer's choice, kept in the settings).
  CommandDef pins;
  pins.id = QStringLiteral("view.comment_pins");
  pins.name = tr("Comment Pins");
  pins.icon = QStringLiteral("comment-pin");
  pins.tooltip = tr("Shows or hides the comments' pins in the view");
  pins.kind = CommandDef::Kind::Action;
  pins.mode = CommandDef::Mode::Any;
  pins.duringCommands = true;
  pins.keywords = {QStringLiteral("comments"), QStringLiteral("pins"), QStringLiteral("markers"),
                   QStringLiteral("notes")};
  pins.run = [this] { setCommentPinsShown(!commentPinsShown()); };
  // Its action, made later by createActions, is made checkable where the
  // View menu takes it (ViewController::createMenus).
  m_registry->add(pins);
}

void MainWindow::setCommentPinsShown(bool shown) {
  saveCommentPinsShown(shown);
  if (QAction* action = m_registry->action(QStringLiteral("view.comment_pins"))) {
    action->setCheckable(true);
    action->setChecked(shown);
  }
  if (m_commentPins != nullptr) {
    static_cast<CommentPinOverlay*>(m_commentPins.data())->setPinsShown(shown);
  }
  qDebug().noquote() << QStringLiteral("Comment pins %1").arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
}

void MainWindow::followComments() {
  QJsonObject answer;
  try {
    answer = queryObject({{QStringLiteral("query"), QStringLiteral("comments")}});
  } catch (const std::exception& error) {
    // A model without comments (or one that refuses the query) has none.
    const QString why = QStringLiteral("Comments not read: %1").arg(mitcad::modelMessage(error.what()));
    if (why != m_loggedCommentsError) {
      m_loggedCommentsError = why;
      qDebug().noquote() << logname::text(why);
    }
  }
  m_commentsAnswer = answer;
  const CommentsShown shown = commentsOf(answer);
  const QVector<CommentShown>& comments = shown.comments;
  // For UI tests: the comments, when they change.
  const QStringList lines = commentLogLines(shown);
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_loggedComments) {
    m_loggedComments = logged;
    for (const QString& line : lines) {
      qDebug().noquote() << line;
    }
  }
  // The marks on the Browser's setups, operations and toolpath patterns
  // (mitcad#7223): those not resolved, as the pins. They have no place, so
  // no pin.
  QVector<std::pair<QJsonObject, QString>> onRows;
  for (const CommentShown& comment : comments) {
    if (comment.status != QLatin1String("resolved") && !comment.orphaned) {
      onRows.append({comment.target, commentTip(comment)});
    }
  }
  if (m_controller != nullptr) {
    m_controller->setCamComments(onRows);
  }
  // The pins, once there is something to pin.
  if (m_commentPins == nullptr && !comments.isEmpty()) {
    auto* overlay = new CommentPinOverlay(m_viewer);
    m_commentPins = overlay;
    overlay->setPinsShown(commentPinsShown());
    // Not while a command takes picks, a sketch is edited or an
    // annotation's pick is waited for: the view's clicks are theirs then.
    overlay->active = [this] { return m_mode == Mode::Idle && !m_session && !m_annotationPick; };
    overlay->clicked = [this](const QString& id) {
      afterEventWhenIdle(*this, this, [this, id] {
        openComments();
        if (auto* window = static_cast<CommentsWindow*>(m_commentsWindow.data())) {
          window->selectComment(id);
        }
        if (m_commentPins != nullptr) {
          static_cast<CommentPinOverlay*>(m_commentPins.data())->setHighlighted(id);
        }
      });
    };
  }
  if (auto* overlay = static_cast<CommentPinOverlay*>(m_commentPins.data())) {
    std::vector<CommentPinOverlay::Pin> pins;
    for (const CommentShown& comment : comments) {
      const CommentPinLook look = commentPinLook(comment);
      if (look == CommentPinLook::Hidden || !comment.place) {
        continue;
      }
      const std::array<double, 3>& at = *comment.place;
      pins.push_back({comment.id, comment.number, gp_Pnt(at[0], at[1], at[2]), look, commentTip(comment)});
    }
    overlay->setPins(pins);
  }
  if (auto* window = static_cast<CommentsWindow*>(m_commentsWindow.data())) {
    window->setComments(comments);
  }
}

bool MainWindow::runCommentCommand(const QJsonObject& command, const QString& what) {
  // As an annotation's change: also while a command's panel is open,
  // outside its undo range.
  const bool inPanel = m_mode == Mode::Command && m_session && !windowReadOnly();
  if (!inPanel && !canChangeModel(true)) {
    const QString readOnly = readOnlyReason();
    const QString why = readOnly.isEmpty() ? changeBlockedReason() : readOnly;
    showHint(why);
    qDebug().noquote() << QStringLiteral("Comment command refused: %1").arg(logname::text(why));
    return false;
  }
  qDebug().noquote() << QStringLiteral("Comment command: %1").arg(loggedCommand(command));
  QJsonArray commands;
  commands.append(command);
  if (!runVisibilityCommands(commands, what)) {
    qDebug().noquote() << QStringLiteral("Comment command refused: %1").arg(logname::text(lastError()));
    return false;
  }
  return true;
}

std::optional<CommentImageFile> MainWindow::captureCommentImage(QWidget* parent) {
  // The view as the user sees it: its frame with the widgets over it (the
  // pins, the sketch overlay), at its resolution; no version watermark.
  QImage frame = m_viewer->grabFramebuffer();
  if (!frame.isNull()) {
    QPainter painter(&frame);
    for (QWidget* overlay : m_viewer->findChildren<QWidget*>(Qt::FindDirectChildrenOnly)) {
      if (overlay->isVisibleTo(m_viewer) && qobject_cast<VersionWatermark*>(overlay) == nullptr) {
        overlay->render(&painter, overlay->pos(), QRegion(), QWidget::DrawChildren);
      }
    }
  }
  qDebug().noquote() << QStringLiteral("Capture and Annotate: the view %1 x %2").arg(frame.width()).arg(frame.height());
  return captureAndAnnotate(parent, m_viewer, frame);
}

QByteArray MainWindow::commentImageBytes(const QString& comment, const QString& image) {
  const CommentsShown shown = commentsOf(m_commentsAnswer);
  const CommentShown* found = commentById(shown.comments, comment);
  const CommentImage* listed = found != nullptr ? commentImageById(*found, image) : nullptr;
  if (listed == nullptr) {
    return QByteArray();
  }
  // The same file, wherever it is attached, is read once.
  const auto cached = m_commentImageBytes.constFind(listed->sha256);
  if (!listed->sha256.isEmpty() && cached != m_commentImageBytes.constEnd()) {
    return cached.value();
  }
  QByteArray bytes;
  try {
    const QJsonObject answer = queryObject({{QStringLiteral("query"), QStringLiteral("comment_attachment")},
                                            {QStringLiteral("comment"), comment},
                                            {QStringLiteral("id"), image}});
    bytes = QByteArray::fromBase64(answer.value(QStringLiteral("data")).toString().toLatin1());
  } catch (const std::exception& error) {
    qDebug().noquote() << QStringLiteral("Comment image not read: %1 %2: %3")
                              .arg(comment, image, logname::text(mitcad::modelMessage(error.what())));
    return QByteArray();
  }
  if (!listed->sha256.isEmpty() && !bytes.isEmpty()) {
    m_commentImageBytes.insert(listed->sha256, bytes);
  }
  return bytes;
}

void MainWindow::addCommentOn(const QJsonObject& target, const QString& label, const QString& logged) {
  QWidget* parent = m_commentsWindow && m_commentsWindow->isVisible() ? m_commentsWindow.data()
                                                                      : static_cast<QWidget*>(this);
  CommentImageChoice images;
  images.attachFile = [](QWidget* from) { return chooseCommentImage(from); };
  images.capture = [this](QWidget* from) { return captureCommentImage(from); };
  bool share = false;
  const std::optional<QString> text =
      askCommentText(parent, tr("Add Comment"), label, false, CommentEntry(), &images, QString(), &share);
  if (!text) {
    return;
  }
  if (runCommentCommand(withImages({{QStringLiteral("cmd"), QStringLiteral("add_comment")},
                                    {QStringLiteral("text"), *text},
                                    {QStringLiteral("target"), target},
                                    {QStringLiteral("author"), QStringLiteral("user")}},
                                   images.chosen),
                        tr("Add Comment"))) {
    qDebug().noquote() << QStringLiteral("Comment added on %1").arg(logged.isEmpty() ? label : logged);
    // Shared as written (mitcad#5776): the comment just added is the last.
    const QJsonArray all = agentCommentsAnswer().value(QStringLiteral("comments")).toArray();
    if (share && !all.isEmpty()) {
      shareOwnComment(QStringLiteral("comment:") + all.last().toObject().value(QStringLiteral("id")).toString());
    }
  }
}

void MainWindow::shareAddedComment(const QJsonObject& command, const QJsonObject& answer) {
  const QString id = answer.value(QStringLiteral("id")).toString();
  QStringList images;
  for (const QJsonValue& image : command.value(QStringLiteral("attachments")).toArray()) {
    const QByteArray bytes =
        QByteArray::fromBase64(image.toObject().value(QStringLiteral("data")).toString().toLatin1());
    images << QString::fromLatin1(QCryptographicHash::hash(bytes, QCryptographicHash::Sha256).toHex());
  }
  const auto share = [this, id, images, text = command.value(QStringLiteral("text")).toString()] {
    // What the press showed and sent, nothing else: the comment by its id,
    // with that text and those images (an agent may edit comments too).
    for (const QJsonValue& value : agentCommentsAnswer().value(QStringLiteral("comments")).toArray()) {
      const QJsonObject comment = value.toObject();
      if (id.isEmpty() || comment.value(QStringLiteral("id")).toString() != id) {
        continue;
      }
      QStringList now;
      for (const QJsonValue& image : comment.value(QStringLiteral("attachments")).toArray()) {
        now << image.toObject().value(QStringLiteral("sha256")).toString();
      }
      if (comment.value(QStringLiteral("text")).toString() == text && now == images) {
        if (shareOwnComment(QStringLiteral("comment:") + id)) { // else it said why
          qDebug().noquote() << QStringLiteral("Comment %1 shared with AI assistants as added").arg(id);
        }
        return;
      }
      break;
    }
    qInfo().noquote() << QStringLiteral("Comment %1 not shared with AI assistants: it is not as it was added").arg(id);
    showWarning(tr("The comment was added but not shared with AI assistants. It waits for your review."));
  };
  if (modelBusy()) {
    afterEventWhenIdle(*this, this, share); // the comments cannot be read now
  } else {
    share();
  }
}

void MainWindow::addChatPictureToComment(const QByteArray& bytes, const QString& name) {
  // After the chat's menu has closed, never while a job computes the model.
  afterEventWhenIdle(*this, this, [this, bytes, name] {
    // The limits of Attach Image… (a PNG or JPEG file of at most 4 MB).
    CommentImageFile image;
    const QString problem = commentImageProblem(bytes, &image);
    if (!problem.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Chat picture not added to a comment: %1").arg(logname::text(problem));
      showWarning(tr("The picture cannot go on a comment: %1.").arg(problem));
      return;
    }
    image.name = name;
    const QString id = QStringLiteral("comment.add");
    // Add Comment's panel open already: the picture joins its images.
    if (!(m_session && m_session->def().id == id)) {
      if (m_mode != Mode::Idle && m_mode != Mode::Sketch) {
        qInfo().noquote() << QStringLiteral("Chat picture not added to a comment: another command is open");
        showWarning(tr("Finish or cancel the open command first, then add the picture."));
        return;
      }
      trigger(id);
      if (!(m_session && m_session->def().id == id)) {
        qInfo().noquote() << QStringLiteral("Chat picture not added to a comment: Add Comment did not start");
        return;
      }
    }
    // As the panel's Attach Image… adds a file; OK adds the comment with it
    // as the one undo step.
    m_commentImages.append(image);
    qDebug().noquote()
        << QStringLiteral("Add Comment image: %1, %2 x %3").arg(logname::file(image.name)).arg(image.width)
               .arg(image.height);
    commandInputsChanged();
  });
}

void MainWindow::openComments() {
  auto* window = static_cast<CommentsWindow*>(m_commentsWindow.data());
  if (window == nullptr) {
    window = new CommentsWindow(this);
    m_commentsWindow = window;
    markDesignWindow(window, QStringLiteral("comments"));
    CommentsWindow::Actions actions;
    actions.selected = [this](const QString& id) { showCommentTarget(id); };
    const auto simple = [this](const char* cmd, const QString& label) {
      return [this, cmd, label](const QString& id) {
        runCommentCommand({{QStringLiteral("cmd"), QString::fromLatin1(cmd)}, {QStringLiteral("id"), id}},
                          label.arg(id));
      };
    };
    actions.resolve = simple("resolve_comment", tr("Resolve %1"));
    actions.remove = simple("delete_comment", tr("Delete Comment %1"));
    // What a reply answers (mitcad#2010): the reply selected in the panel,
    // or with the comment's row its latest reply, else the comment.
    const auto answered = [this](const QString& id, int selectedReply) {
      const QVector<CommentShown> comments = commentsOf(m_commentsAnswer).comments;
      const CommentShown* comment = commentById(comments, id);
      if (comment == nullptr) {
        return std::pair<QString, CommentEntry>();
      }
      return std::pair<QString, CommentEntry>(comment->label,
                                              commentEntry(*comment, commentAnswered(*comment, selectedReply)));
    };
    const auto selectedReply = [this] {
      const auto* panel = static_cast<CommentsWindow*>(m_commentsWindow.data());
      return panel != nullptr ? panel->selectedReply() : 0;
    };
    actions.reply = [this, answered, selectedReply](const QString& id) {
      const int reply = selectedReply();
      afterEventWhenIdle(*this, this, [this, id, reply, answered] {
        const auto [label, answers] = answered(id, reply);
        // Images too (mitcad#2011): a file, or the view captured and
        // marked up.
        CommentImageChoice images;
        images.attachFile = [](QWidget* from) { return chooseCommentImage(from); };
        images.capture = [this](QWidget* from) { return captureCommentImage(from); };
        bool share = false;
        const std::optional<QString> text =
            askCommentText(m_commentsWindow.data(), tr("Reply to Comment %1").arg(commentNumber(id)), label, false,
                           answers, &images, QString(), &share);
        if (text && runCommentCommand(withImages({{QStringLiteral("cmd"), QStringLiteral("reply_comment")},
                                                  {QStringLiteral("id"), id},
                                                  {QStringLiteral("text"), *text},
                                                  {QStringLiteral("author"), QStringLiteral("user")}},
                                                 images.chosen),
                                      tr("Reply to %1").arg(id)) &&
            share) {
          // Shared as written (mitcad#5776): the reply just added is the
          // comment's last.
          for (const QJsonValue& value : agentCommentsAnswer().value(QStringLiteral("comments")).toArray()) {
            const QJsonObject comment = value.toObject();
            if (comment.value(QStringLiteral("id")).toString() == id) {
              shareOwnComment(QStringLiteral("reply:%1/%2")
                                  .arg(id)
                                  .arg(comment.value(QStringLiteral("replies")).toArray().size()));
            }
          }
        }
      });
    };
    actions.reopen = [this, answered, selectedReply](const QString& id) {
      const int reply = selectedReply();
      afterEventWhenIdle(*this, this, [this, id, reply, answered] {
        const auto [label, answers] = answered(id, reply);
        // Why it is open again, for the agent: a reply, if one is given.
        const std::optional<QString> text = askCommentText(
            m_commentsWindow.data(), tr("Reopen Comment %1").arg(commentNumber(id)), label, true, answers);
        if (!text) {
          return;
        }
        QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("reopen_comment")}, {QStringLiteral("id"), id}};
        if (!text->isEmpty()) {
          command.insert(QStringLiteral("text"), *text);
          command.insert(QStringLiteral("author"), QStringLiteral("user"));
        }
        runCommentCommand(command, tr("Reopen %1").arg(id));
      });
    };
    // Edit… (mitcad#3549): the selected comment or reply in the composer,
    // with its text and a row per image; OK sends what changed as one
    // edit_comment, one undo step; Cancel or nothing changed sends nothing.
    actions.edit = [this, selectedReply](const QString& id) {
      const int reply = selectedReply();
      afterEventWhenIdle(*this, this, [this, id, reply] {
        const QVector<CommentShown> comments = commentsOf(m_commentsAnswer).comments;
        const CommentShown* comment = commentById(comments, id);
        if (comment == nullptr || reply < 0 || reply > comment->replies.size()) {
          return;
        }
        const CommentEntry entry = commentEntry(*comment, reply);
        CommentImageChoice images;
        images.attachFile = [](QWidget* from) { return chooseCommentImage(from); };
        images.capture = [this](QWidget* from) { return captureCommentImage(from); };
        images.editing = true;
        images.existing = entry.images;
        const QString title = reply > 0 ? tr("Edit Reply %1 to Comment %2").arg(reply).arg(comment->number)
                                        : tr("Edit Comment %1").arg(comment->number);
        const std::optional<QString> text =
            askCommentText(m_commentsWindow.data(), title, comment->label, false, CommentEntry(), &images, entry.text);
        if (!text) {
          return;
        }
        QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_comment")}, {QStringLiteral("id"), id}};
        if (reply > 0) {
          command.insert(QStringLiteral("reply"), reply);
        }
        bool changed = false;
        if (*text != entry.text.trimmed()) {
          command.insert(QStringLiteral("text"), *text);
          changed = true;
        }
        if (!images.removed.isEmpty()) {
          command.insert(QStringLiteral("remove_attachments"), QJsonArray::fromStringList(images.removed));
          changed = true;
        }
        if (!images.chosen.isEmpty()) {
          command = withImages(command, images.chosen);
          changed = true;
        }
        const QString row = reply > 0 ? QStringLiteral("%1 reply %2").arg(id).arg(reply) : id;
        if (!changed) {
          qDebug().noquote() << QStringLiteral("Comment edit unchanged: %1").arg(row);
          return;
        }
        if (runCommentCommand(command, reply > 0 ? tr("Edit Reply to %1").arg(id) : tr("Edit Comment %1").arg(id))) {
          qDebug().noquote() << QStringLiteral("Comment edited: %1").arg(row);
        }
      });
    };
    // The viewer's Remove Image (mitcad#3549): that image off its comment
    // or reply, one undo step; the panel follows with the next refresh.
    actions.removeImage = [this](const QString& comment, const QString& image) {
      afterEventWhenIdle(*this, this, [this, comment, image] {
        if (runCommentCommand({{QStringLiteral("cmd"), QStringLiteral("remove_comment_attachment")},
                               {QStringLiteral("comment"), comment},
                               {QStringLiteral("id"), image}},
                              tr("Remove Image"))) {
          qDebug().noquote() << QStringLiteral("Comment image removed: %1 %2").arg(comment, image);
        }
      });
    };
    actions.retarget = [this](const QString& id) { afterEventWhenIdle(*this, this, [this, id] { retargetComment(id); }); };
    actions.imageBytes = [this](const QString& comment, const QString& image) {
      return commentImageBytes(comment, image);
    };
    window->setActions(std::move(actions));
    // No pin ringed once it closes.
    connect(window, &QDialog::finished, this, [this] {
      if (m_commentPins != nullptr) {
        static_cast<CommentPinOverlay*>(m_commentPins.data())->setHighlighted(QString());
      }
    });
  }
  const QVector<CommentShown> comments = commentsOf(m_commentsAnswer).comments;
  window->setComments(comments);
  showDialog(window);
  if (!nativeDialogsActive()) {
    window->raise();
    window->activateWindow();
  }
  qDebug().noquote() << QStringLiteral("Comments window opened: %1 comment(s)").arg(comments.size());
}

void MainWindow::retargetComment(const QString& id) {
  if (m_mode != Mode::Idle || m_session) {
    showHint(changeBlockedReason());
    return;
  }
  // A target selected already is the new one; otherwise the panel waits
  // for a pick.
  Selection preselection;
  if (m_selection.size() == 1 && commentTargetOf(m_selection.first(), QString(), false).has_value()) {
    preselection = m_selection;
  }
  m_commentRetarget = id;
  qDebug().noquote() << QStringLiteral("Comment retarget started: %1").arg(id);
  startCommand(QStringLiteral("comment.retarget"), preselection, [this](bool committed) {
    qDebug().noquote() << QStringLiteral("Comment retarget %1: %2")
                              .arg(committed ? QStringLiteral("done") : QStringLiteral("cancelled"), m_commentRetarget);
    m_commentRetarget.clear();
  });
}

void MainWindow::showCommentTarget(const QString& id) {
  const QVector<CommentShown> comments = commentsOf(m_commentsAnswer).comments;
  const CommentShown* comment = commentById(comments, id);
  if (comment == nullptr) {
    return;
  }
  if (m_commentPins != nullptr) {
    static_cast<CommentPinOverlay*>(m_commentPins.data())->setHighlighted(id);
  }
  // The target as a selection, where it is still in the design.
  const QJsonObject& target = comment->target;
  Selection items;
  if (!comment->orphaned) {
    const QString occurrence = target.value(QStringLiteral("occurrence")).toString();
    const QString body = target.value(QStringLiteral("body")).toString();
    const QString sketch = target.value(QStringLiteral("sketch")).toString();
    const QString feature = target.value(QStringLiteral("feature")).toString();
    if (!body.isEmpty()) {
      SelectionItem item{SelectKind::Body, body, QString(), QString(), occurrence};
      const std::pair<const char*, SelectKind> named[] = {
          {"face", SelectKind::Face}, {"edge", SelectKind::Edge}, {"vertex", SelectKind::Vertex}};
      for (const auto& [key, kind] : named) {
        if (target.contains(QLatin1String(key))) {
          item.kind = kind;
          item.name = target.value(QLatin1String(key)).toString();
        }
      }
      items.append(item);
    } else if (!sketch.isEmpty()) {
      const bool curve = target.contains(QStringLiteral("curve"));
      const QString name = target.value(curve ? QStringLiteral("curve") : QStringLiteral("point")).toString();
      if (!name.isEmpty()) {
        items.append(SelectionItem{curve ? SelectKind::SketchCurve : SelectKind::SketchPoint, sketch, name, QString(),
                                   QString()});
      }
    } else if (!feature.isEmpty()) {
      const DocumentSnapshot::Feature* made = m_snapshot.feature(feature);
      items.append(SelectionItem{SelectKind::Feature, feature, QString(), QString(),
                                 made != nullptr ? m_snapshot.firstOccurrence(made->component) : QString()});
    }
  }
  if (target.value(QStringLiteral("design")).toBool()) {
    // The whole design (mitcad#2010): nothing to select, no place to frame.
    showHint(tr("Comment %1 is on the whole design.").arg(comment->number));
  } else if (target.contains(QStringLiteral("parameter"))) {
    showHint(tr("Comment %1 is on the parameter %2 (Edit › Edit Parameters…).")
                 .arg(comment->number)
                 .arg(target.value(QStringLiteral("parameter")).toString()));
  } else if (comment->orphaned) {
    showWarning(tr("The target of comment %1 is no longer in the design: select another and Retarget.")
                    .arg(comment->number));
  }
  // Selected and framed only outside commands and sketches.
  if (m_mode != Mode::Idle || m_session) {
    return;
  }
  // A setup, an operation or a toolpath pattern (mitcad#7223): its row in
  // the Browser; the view has nothing of it to frame.
  if (const QString row = m_controller != nullptr ? m_controller->camTargetName(target) : QString();
      !comment->orphaned && !row.isEmpty() && m_controller->revealCam(target)) {
    qDebug().noquote() << QStringLiteral("Comment target shown: %1: %2 (in the Browser)").arg(id, row);
    return;
  }
  std::vector<gp_Pnt> places;
  QString moved = QStringLiteral("none");
  if (!items.isEmpty()) {
    setSelection(items);
    QString missing;
    if (!mcpItemCorners(items, places, &missing)) {
      places.clear();
    }
  }
  if (!places.empty()) {
    moved = revealInView(*m_viewer, places, true);
  } else if (comment->place) {
    // A free point, or a target that is gone: its place, at the same zoom.
    const std::array<double, 3>& at = *comment->place;
    moved = revealInView(*m_viewer, {gp_Pnt(at[0], at[1], at[2])}, false);
  }
  qDebug().noquote() << QStringLiteral("Comment target shown: %1: %2 (view %3)")
                            .arg(id, items.isEmpty() ? QStringLiteral("nothing selected") : summarize(items), moved);
}

} // namespace mitcad
