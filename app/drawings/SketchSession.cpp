// SPDX-License-Identifier: MIT
// The open drawing sketch's undo steps and which commands are its own
// (mitcad#6820, DrawingTools.hpp, SketchSession): Finish Sketch merges and
// Cancel Sketch takes back the sketch's steps only. Plain Qt Core: the unit
// test drawing_sketch_session reads it.
#include "DrawingTools.hpp"

#include <QJsonObject>
#include <QSet>
#include <QString>

namespace mitcad::drawings {
namespace {

// The commands that change no design and leave no undo step
// (core/model-api/src/reference/): what the application sends by itself
// while a sketch is open (the drafting fonts and aliases, the file's state),
// files written, the drafting selection and poses.
bool leavesNoStep(const QString& cmd) {
  static const QSet<QString> none{
      // The history's own, and a command panel's checkpoints.
      QStringLiteral("undo"),
      QStringLiteral("redo"),
      QStringLiteral("merge_undo"),
      QStringLiteral("begin_command"),
      QStringLiteral("restore_command"),
      QStringLiteral("discard_command"),
      // The results, the file's state and the window's context.
      QStringLiteral("recompute"),
      QStringLiteral("clear_cache"),
      QStringLiteral("update_links"),
      QStringLiteral("mark_saved"),
      QStringLiteral("set_version_release"),
      QStringLiteral("set_file_name"),
      QStringLiteral("set_constraint_questions"),
      QStringLiteral("embed_library_texture"),
      // The drafting command line's settings, and the selection.
      QStringLiteral("drafting_aliases"),
      QStringLiteral("drafting_hatch_patterns"),
      QStringLiteral("drafting_font_setup"),
      QStringLiteral("drafting_select"),
      // Files written.
      QStringLiteral("export"),
      QStringLiteral("export_sketch"),
      QStringLiteral("export_drawing"),
      QStringLiteral("export_cut_sheet"),
      QStringLiteral("export_saw_plan"),
      QStringLiteral("export_flat_pattern_dxf"),
      QStringLiteral("export_bend_table"),
      QStringLiteral("export_script"),
      QStringLiteral("export_notebook"),
      QStringLiteral("export_quote_package"),
      QStringLiteral("export_wing_production"),
      QStringLiteral("post_cut_sheet"),
      QStringLiteral("drafting_export_dxf"),
      QStringLiteral("drafting_export_dwg"),
      QStringLiteral("save_drawing_template"),
      // Poses of the session.
      QStringLiteral("pose_occurrence"),
      QStringLiteral("pose_by_move"),
      QStringLiteral("set_assembly_pose"),
      QStringLiteral("reset_assembly_pose"),
      QStringLiteral("pose_occurrences"),
      QStringLiteral("undo_pose"),
      QStringLiteral("redo_pose"),
      QStringLiteral("set_movement_level"),
  };
  return none.contains(cmd);
}

} // namespace

void SketchSession::stepMade(int before, int after) {
  if (enterDepth < 0 || before < 0 || after < 0 || before == after) {
    return;
  }
  // Steps from before the sketch were taken back in it, and a new one made
  // in their place: the sketch's own start there.
  if (before < enterDepth) {
    enterDepth = before;
  }
  topDepth = after;
}

void SketchSession::stepRedone(int before, int after) {
  if (enterDepth < 0 || before < 0 || after <= before) {
    return;
  }
  // Past the sketch's own steps, all of them there: an edit from before the
  // sketch was opened, which was undone then.
  if (before >= topDepth) {
    enterDepth = after;
    topDepth = after;
  }
}

bool SketchSession::owns(const QJsonObject& command) const {
  if (view <= 0) {
    return false;
  }
  const QString cmd = command.value(QStringLiteral("cmd")).toString();
  QJsonObject address;
  if (cmd == QStringLiteral("edit_drawing_sketch")) {
    address = command;
  } else if (cmd.startsWith(QStringLiteral("sketch."))) {
    // The Design sketch editor's commands name it so (mitcad#5837).
    address = command.value(QStringLiteral("drawing_sketch")).toObject();
  }
  // The drawing by its id or its name, as the model finds it.
  const QString named = address.value(QStringLiteral("drawing")).toString().trimmed();
  return !named.isEmpty() && (named == drawing || named == drawingName) &&
         address.value(QStringLiteral("view")).toInt() == view &&
         address.value(QStringLiteral("sketch")).toInt() == sketch;
}

bool SketchSession::endedBy(const QJsonObject& command) const {
  const QString cmd = command.value(QStringLiteral("cmd")).toString();
  return view > 0 && !cmd.isEmpty() && !leavesNoStep(cmd) && !owns(command);
}

} // namespace mitcad::drawings
