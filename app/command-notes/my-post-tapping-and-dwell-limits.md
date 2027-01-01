# Save as My Post: tapping cycles, dwell limits and the Tool Change Height

- **Where:** the dialog *Save as My Post* (`camMyPostDialog`) of a milling
  post, from Post Process or Edit Machine's Controller.
- **First move up** (`camMyPostFirstRetract`): a line that starts with `G53`
  may name `{change_z}`, the machine's Tool Change Height, as the copy of
  Centroid CNC12 does.
- **Dwell limits** (`camMyPostDwellLimits`, after Dwell): the shortest and
  the longest dwell in seconds, `0.01 327.67`; empty: none (the key left
  out). Anything but two numbers: "Type the dwell limits as two numbers in
  seconds: the shortest and the longest." under the form, nothing saved.
- **Tapping cycles** are lines of their own:
  [every setting, cycle and operation lines](my-post-editor.md).
- **Length offset within the tool numbers**
  (`camMyPostOffsetInToolNumbers`) stores `offset_in_tool_numbers`.
- **Work offset per copy** (`camMyPostWorkOffsetPerCopy`) stores
  `work_offset_per_copy`: a pattern's copies in work offsets of their own.
- **Model:** `cam_my_post_put` (core/model-api/src/reference/manufacturing.md,
  "CAM: posts of your own"). **Test:** none of the UI; the model's tests
  (`core/cam/src/my_post/tests.rs`).
