# Configurations and parameter terminology

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

### Configurations

The configuration words were decided by the owner on 2 November 2026
(mitcad#968); their texts follow this page's general rules. The code, the
JSON, the command names and the test logs may keep *Domain*, *driven*,
*closed*, *socket*, *cascade* and *moves*; user-facing text in the
configuration context does not. A *driven dimension*, slicer presets, a
table's rows in general and the other uses of these words outside
configurations are not affected.

| Term | What it is | In the code |
|---|---|---|
| **Configurations** | The design's configuration capabilities: its options, rows, rules and bindings; the design as a family of products. UI: the *Configurations…* window, the *Configuration* bar and panel. Not another name for a saved row, and not a configuration of the program (that is a preference or a setting). | `Configurations` (`core/model-base/src/configurations.rs`), `ConfigurationsDialog`, `ConfigurationBar` |
| **Option** | A user parameter included in the configuration. Its value is chosen by the user or calculated by a formula (*By formula*). Not a command's input or a setting, which user-facing text calls an input or a setting where both could be meant. | `Configurations::options`, `OptionReport` |
| **Row**, **configuration row** | A named, saved combination of option values. A row may also set other parameters (its *parameter columns*) and carry bill-of-materials data (designation, part number, supplier URL). *Row* within the configuration UI; *configuration row* where an ordinary table row could be meant (Components in This Design's column *Configuration Row*, which lists presets and rows alike). Not *configuration*. Where a row is chosen (the owner, 29 November 2026, partly reversing "not preset" of 2 November): an open table's row is a **Preset**, its chooser labelled *Preset*, a combination of no row *Custom*; a closed table (*Only these rows*) has no chooser where its options choose the row (`rows_by_options`: a row option, every row giving each one, no two rows of one combination), the row being shown read-only under the options (its designation, else its name), and else the *Row* chooser, *No row* for none. UI: the *Rows* tab (whose lead line says that without Only these rows a row is a preset), the bar's and the form's *Preset* or *Row* chooser, Derived Component's *Preset* or *Row*. | `ConfigurationRow`, `forms::RowChoice` |
| **Combination** | Option values considered together, such as Black and 1000 mm. An allowed combination need not have a saved row. | `configure` `values`, `RuleViolation` |
| **Possible values** | The option's defined values before configuration restrictions: a list, a range, the values of a table column, or no value limits of its own. Replaces *Domain* in user-facing text. With *Only these rows*, an option without limits of its own shows what the rows allow, *the rows' values (7)*, the values in its tooltip (mitcad#2691), not *free*. UI: the Options tab's *Possible Values* column, *Edit Possible Values…*. | `Domain`, `OptionReport::domain`, `configurations::rowValues` |
| **Allowed values** | The possible values left after the restrictions for the current choices: the rules, and *Only these rows*. Distinct from possible values: Length's possible values 300–2000 mm leave, after choosing Black, the allowed values 300–1000 mm under the rule *Black is short*. UI: the bar's choosers offer them; tooltips *Allowed values: …*, *Restricted by …*. | `OptionReport::allowed`, `restricted_by` |
| **Value** | The option's current text or evaluated number. Replaces the misleading Options column *Default*. UI: the Options tab's *Value* column. | `OptionReport::value`, `text`; `configurations::valueCell` |
| **Expression** | What determines a value; the value is its evaluated result. An unevaluated formula is never shown as the current value: a By Formula option's Value is its result, its expression in the tooltip. | `OptionReport::expression` |
| **By formula** | The option's value is calculated from its expression rather than chosen in the configuration controls; neither a chooser nor automatic adjustment sets it. A neutral state, not a problem. Replaces *Driven* for options. UI: the *By Formula* column, the tooltip *By formula: …*. | `OptionReport::driven` |
| **Default row** | The row used, for example, when a library component is inserted without another row chosen; automatic adjustment of a text option prefers its value. A real default, distinct from the current Value. UI: *Set as Default* (its name in bold). | `Configurations::default` |
| **Only these rows** | The checkbox that restricts the allowed combinations to the rows listed in the Rows tab; its tooltip "Allow only the combinations listed in the Rows tab". Unchecked, a combination must still keep to the possible values and the rules. Replaces *Closed*; user-facing text describes the restriction rather than teaching open and closed tables. The restriction's name in moves and refusals is *Only these rows*. | `Configurations::closed`, `CLOSED_TABLE` |
| **Rule** | A condition and the restrictions it puts on the allowed values or combinations. A rule narrows or refuses choices; it is not a formula or an assignment that computes a parameter. | `ConfigurationRule` |
| **Parameter column** | A row column that sets a parameter other than an option, such as a screw's diameter or pitch. Such a parameter is not a user-selectable option. UI: *Add Column…*, *Remove Column*. | `Configurations::parameters` |
| **Binding** | A property that follows a value, a condition or an expression. UI: the *Bindings* tab, whose filter is *Option:* (it filters the bindings by option). | `BindingEntry` |

**Describing the behaviour.**

- MitCad checks the options in their order and, when necessary, adjusts
  later values to allowed values. Say so in plain words; *cascade* is not
  a word users need. It is the options' order, not an order in which the
  rules run.
- An automatic value change is an **adjustment** (*adjust*, *automatic
  adjustment*), not a *move*. Move/Copy and the structure moves keep their
  words.
- **Refused** is a configuration change that was not applied, with its
  reason and rule. The levels ([Messages and severity](severity.md#outcomes)):
  an automatic adjustment is Information, a refused change an Error, and
  By formula a neutral state.
- An incomplete rule's **empty place** (a **dashed place** when its look
  is meant), not a socket or a slot. Say the next action where it is
  known: *Choose an option*, *Enter a value*, *Add a condition*, *Add an
  action* (`emptyPlaceHint`). Dashed empty places stay distinct from the
  error and warning outlines and badges; their dashes are in the
  secondary text's colour (`TextSecondary`), at least 3:1 on both themes
  (mitcad#2691: the palette's Mid all but vanished on the dark one).
- A rule that warns (`warn`) allows the values; the Rules tab's lead
  line says that rules may warn, the palette lists warn under a heading of
  its own, *Warnings*, apart from the Actions that take values away, and
  the rules list marks a rule that warns with *warns* after its name in
  the secondary text (no status hue: it is no problem), its tooltip the
  messages (*Warns: …*). The list has no header row: its label *Rules*
  names it, and its second column (a problem's badge or *warns*) has no
  one word.

### Parameter forms

The words of a design's form (mitcad#2691,
[parameter-forms.md](../parameter-forms.md)). The JSON keeps
`published`, `formula`, `overridden`, `driven` and `rows`; user-facing
text says:

| Term | What it is | In the code |
|---|---|---|
| **Form** | A design's published parameters as the person who uses the design sees them: a section per parameter group, a control per parameter, its help, the configuration's rows. UI: Edit Parameters' *Form* tab, *Form Properties…*. Not the sculpted body of the *Form* and *Edit Form* commands: where both could be meant, *parameter form*. | `ParameterForm` (`app/forms/`), the `form` query |
| **Published** | A user parameter that is on the design's form, by its own choice or its group's; the others are internal helpers. The ★ of Edit Parameters publishes a parameter. It replaces *favorite* (decided with mitcad#2691, as the model's `published` replaces `favorite`): the card that edits the published parameters' values is the **Published Parameters** card (*Favorite Parameters* before; its command and the Manage tab's button label *Published*), and the group at the top of Edit Parameters is *Published*. One card, not two (the owner, 29 November 2026): while the design has options or rows, the *Configuration* card (the Docked panel too) shows the form first, its rows' drop-down or the row shown, in place of its own choosers of those options, and the Published Parameters card is not shown. *Favorite* stays for the library's, the appearances' and the profiles' favorites. | `published` (`favorite` its old name in the JSON), `FavoriteParametersCard` (the code keeps the name) |
| **Form properties** | How a parameter or a group shows on the form: its label, help, widget, the condition it is shown under, a parameter's type and formula, a group's icon, whether it starts collapsed and the order of what is in it. UI: *Form Properties…* in the context menu of a parameter's or a group's row and of a field or a section on the Form tab, and its dialog *Form Properties of Width*. | `FormPropertiesDialog` |
| **Label**, **Help** | The name a field or a section shows instead of the parameter's or the group's own name, and the sentence shown as its help. Written by the designer and shown as written: the form never changes their case. | `label`, `help` |
| **Visible when** | The condition under which a field or a section is shown; a hidden one takes no room. Not *suppressed* or *hidden* in the Browser's sense. | `visible_when`, `visible` |
| **By formula** (a field) | A parameter whose value is its formula's, as an option's (above). A value typed on the form overrides the formula, which is kept; the field's reset button, *Back to the formula*, makes it By formula again. A field driven by another formula is read-only, its tooltip *By formula: …*. A state, not a problem. | `formula`, `overridden`, `driven` |
| **Preset**, **Row** (on a form) | The configuration's rows as Configurations (above) offers them: an open table's in the form's *Preset* drop-down, *Custom* for a combination of none; a closed table's row its options chose shown under the fields, read-only (its designation, else its name), with no drop-down; else the *Row* drop-down, *No row* for none (the owner, 29 November 2026). | `rows`, `row`, `closed`, `rows_by_options` |
| **Per occurrence** | A published parameter that an inserted design keeps for each occurrence (a label's text), not for the component: Form Properties' check *Per occurrence*. Edit Options… changes it in the occurrence it was opened on, its fields under their own heading *This occurrence (Cable box:1)*. | `per_occurrence` |
| **Bound** (an option on a form) | An inserted component's option that follows a formula of the parent design's parameters, set with the field's **fx** button: its field shows the formula in the one fx style. Not *By formula*, which is the option's own design's formula. | `bindings`, a formula in `parameters` |
| **All N occurrences**, **Only Cable box:1** | Edit Options' scope (*Apply to*) when the component has several occurrences: the component changes, or only the occurrence it was opened on, named as its Browser row names it (*Only this occurrence* where it has no name), which then uses a component of these values (an existing one when one has them). | `occurrence` of `set_component_parameters` |

**Where Used** (mitcad#3112). What a parameter controls is shown by one
read-only window, *Where Used* (its menu item *Where Used…* everywhere:
Edit Parameters' rows, every value field's right-click menu, a sketch
dimension's menu; not *Find Usages*, *References* or *Dependents*). A
use is named by its owner and its dimension, field or formula in words
(*Sketch1*, *Length dimension d1*, *Distance (d3)*, *Formula of depth*),
never by ids or a definition's slot; how it is reached is *Directly* or
*Through depth* (the parameters between, from the inspected one
outwards). Such a window only reads: it is no command and no undo step,
and it leaves the selection and an open command's inputs as they were.
