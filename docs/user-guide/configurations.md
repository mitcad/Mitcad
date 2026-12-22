This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Configurations

A configurable design stands for a family of products: a shelf in two
colors and any length from 300 to 2000 mm, a screw in its sizes. Whoever
uses the design chooses a value for each **option**, such as Color and
Length. A **row** is a named, saved combination of the options' values,
with a designation and a part number. **Rules** take away the values and
combinations that are not allowed. A configuration only sets parameters:
an option is a user parameter, and everything that uses it (dimensions,
features, other parameters through their expressions) changes with it.

The words the window uses:

- An option's **possible values** are the values it can have at all: a
  list, a range, the values of a table column, or no limits of its own.
- Its **allowed values** are what is left of them for the current
  choices, once the rules (and **Only these rows**, if it is on) have
  taken values away. Length's possible values are 300–2000 mm; after you
  choose Black, the rule *Black is short* leaves the allowed values
  300–1000 mm.
- A **combination** is the options' values together, such as Black and
  1000 mm. An allowed combination does not need a row of its own.
- An option's **value** is its current value. An option can be **by
  formula**: its value is calculated from its expression, and no chooser
  sets it.

This chapter builds one example from the start to the end, a shelf:

| | |
|---|---|
| Options | **Color**: Black or White. **Length**: 300 mm to 2000 mm, in steps of 10 mm |
| Row | **Standard**: White, 1200 mm |
| Rule | **Black is short**: when Color is Black, Length is at most 1000 mm |

The steps say what you do, in the order you do it. What MitCad does
behind them is in [How MitCad applies rules](#how-mitcad-applies-rules)
at the end, and the window's other controls are in [More in the
Configurations window](#more-in-the-configurations-window).

### 1. When you need configurations

Use configurations when a design is made or sold in sizes or colors, and
the choice must stay valid: a chooser for each option at the top of the
browser, rows with their designation and part number for the bill of materials,
and rules that keep out the combinations that are not made. A design that
is inserted from a library offers the same choosers ([Components with
options](libraries.md#components-with-options)).

If you only change a length now and then, you do not need them: change
the parameter in **Edit Parameters**
([Parameters and expressions](browser-timeline-and-parameters.md#parameters-and-expressions)).

A configuration starts from user parameters. The shelf is a board whose
extrusion distance is the user parameter **Length** (`1500 mm`), and a
text parameter **Color** (`'White'`, unit **Text**) that the board's
appearance can follow ([Values that follow
parameters](browser-timeline-and-parameters.md#values-that-follow-parameters)). Make them in Change
Parameters first.

![The Parameters window with the user parameters Color and Length](../images/configurations/shelf-1-parameters.png)

### 2. Make the options

1. Open **Configurations…** from the Manage tab (beside **Edit
   Parameters**) or from **Edit › Configurations…**. The window
   has the tabs **Options**, **Rows**, **Rules** and **Bindings**. Each tab
   starts with a line that says what it is for; the Options tab's says
   "Options are the choices a user of this design makes, such as Color or
   Length. Each option is a user parameter." While the tab is empty, it
   says "No options yet. Add Option… makes a parameter an option."
2. Click **Add Option…**, choose **Color** and click **OK**. Do the same
   for **Length**. (With **New Parameter** in the same list you can make a
   new user parameter here: its name, unit and value.)
3. Give each option the values it can have. Double-click its **Possible
   Values** cell (or select the option and click **Edit Possible
   Values…**):
   - Color: **List**, with `Black` and `White` on lines of their own.
   - Length: **Range**, minimum `300 mm`, maximum `2000 mm`, step
     `10 mm`.
4. Keep the order: Color first, then Length. The options are chosen in
   this order, and an option's value can limit only the options after it,
   so put first the option that decides the most. Drag an option to its
   place, or select it and click **Move Up** or **Move Down**.

The possible values are stored as the parameter's limits, so Edit
Parameters shows them too. **Value** is the option's current value
(1500 mm for Length); it follows every choice you make later.

![The Options tab with Color and Length and their possible values](../images/configurations/shelf-2-options.png)

### 3. Choose in the Configuration bar

Close the window. Above the browser, the **Configuration** panel now
has a chooser for each option, in their order: a list for Color, and a
field and a slider for Length. Type `1200` in the Length field and
press Enter: the board is now 1200 mm long.

Each choice is one step to undo, and the design is computed again at
once.

![The Configuration bar with Color White and Length 1200 mm](../images/configurations/shelf-3-bar.png)

### 4. Add a row

A row saves a combination under a name, for the bill of materials and for a
quick choice. The Rows tab's line says "A row is a ready-made combination
of the options, with its designation and part number. Without Only these
rows, a row is a preset that fills in the options."; while the tab is
empty, it says "No rows yet. Add Row saves the options' values as a row."

1. Open **Configurations…** again and click the **Rows** tab.
2. Click **Add Row**. The new row, **Row1**, has the options' values as
   they are now: White and 1200 mm.
3. Double-click its **Name**, type `Standard` and press Enter.
4. Fill in **Designation**, **Part Number** and **Supplier URL** if the
   bill of materials needs them. Type a text without quotes (`White`) and a
   number with or without its unit (`1200` is `1200 mm` for a length).
5. Select the row and click **Set as Default**: its name turns bold. The
   **default row** is the row a library component is inserted with when
   no other row is chosen, and when MitCad adjusts a text option it
   prefers the default row's value. It is not the same as an option's
   current value.

The first box of the Configuration bar, **Preset**, now chooses a row:
**Standard** sets White and 1200 mm at once, and you can still change
each option after it. When the options match no preset, the box says
**Custom**. The line above the sheet names the row that the options
match now. (With **Only these rows**, the options choose the row and the
bar shows it under them instead of the box.)

![The Rows tab with the row Standard](../images/configurations/shelf-4-rows.png)

### 5. Add the rule

The shelf is not made longer than 1000 mm in black. The rule **Black is
short** says so. The Rules tab's line says "Rules take away values and
combinations that are not allowed, or warn about them. Most designs need
none."; while there
are no rules, it says "No rules yet. A rule is, for example: when Color
is Black, Length is at most 1000 mm."

1. Click the **Rules** tab, then **Add** and **Empty rule**.
2. The new rule's name is ready to be typed: type `Black is short` and
   press Enter.
3. Click the **Text** under the blocks (or press Alt+T). While the rule is
   empty, the text shows an example made from your options. Type the
   rule, one line per part, with **Shift+Enter** between the lines:

   ```text
   when Color == 'Black'
   then Length max 1000 mm
   ```

   A text goes in single quotes (`'Black'`), and a number has its unit
   (`1000 mm`).
4. Press **Enter**. MitCad reads the lines and saves the rule, as one
   step to undo. Leaving the text saves it too, and **Esc** brings back
   the saved text instead.

The blocks above the text show the same rule, and the list on the left
shows it without a warning mark. If a line cannot be read (an option
that the design does not have, a number without its unit), MitCad marks
the line, the line under the blocks says where and why (for example
*Line 2, column 17: 1000 needs a unit: Length is in mm (1000 mm)*), and
nothing is saved until you correct it.

You can also start from a template. **Add › Limit a range when…** makes a
complete rule from the design's options at once, `when Color ==
'Black'` and `then Length max 2000 mm`, named *Limit Length when Color is
Black*, and saves it. Change `2000 mm` to `1000 mm` in the text and press
Enter (or double-click the number's block), and rename the rule
(double-click its name, or press F2). The other templates are in
[Rules](#rules).

![The Rules tab with the rule Black is short as text and as blocks](../images/configurations/shelf-5-rule.png)

### 6. When a choice breaks a rule

Close the window and choose **Black** in the Configuration bar. Length
was 1200 mm, which is not one of Black's allowed values, so MitCad
adjusts it to the nearest allowed value, 1000 mm. A notice under the
choosers and the status bar say what was adjusted and why: *Length
1200 mm → 1000 mm: Black is short*. The board follows, and the Length
slider now ends at 1000 mm. The choice and its adjustment are one step
to undo.

![The Configuration bar after choosing Black: Length adjusted to 1000 mm, with the notice](../images/configurations/shelf-6-moved.png)

- Choosing **White** again keeps 1000 mm: rules only take values away,
  they never set one back. Choose the row **Standard** to get 1200 mm.
- A value that a rule does not allow is not written. In the Rows tab, a
  row with Black whose Length you type as `1500` keeps its old value; the
  cell stays red, and its tooltip names the rule.
- A row that breaks a rule (for example because the rule came later) is
  marked in yellow in the cells the rule is about, with the rule in the
  tooltip.
- When no adjustment can repair a choice (a rule that forbids a
  combination, for example), the choice is refused, and the message names
  the rule.

The shelf is done: two options, a row and a rule.

### More in the Configurations window

Every change in the window is one step to undo. A change that MitCad
refuses stays in its cell in red, and the cell's tooltip and the line
under the tabs say why. You cannot change the configuration while a
sketch or a command panel is open. The **Bindings** tab lists what follows
the options ([Values that follow parameters](browser-timeline-and-parameters.md#values-that-follow-parameters)).

#### Options

- **Add Option…** makes a user parameter an option, or makes a new one
  with **New Parameter** (its name, unit and value; unit `Text` for a
  text such as a color name). **Remove Option** takes the option out of
  the configuration and out of the rows; the parameter stays.
- **Possible Values** are the values the option can have before rules
  and rows restrict them: a **list** of values (`Black`, `White`;
  `300 mm`, `500 mm`, `800 mm`), a **range** (a minimum, a maximum and a
  step), a **table column**, or **free** (no limits of its own). A text
  option is a list, a table column or free. When rules restrict the
  option now, the cell's tooltip shows its allowed values and the rules.
- A **table column** takes the option's values from a column of one of
  the design's tables ([Tables](browser-timeline-and-parameters.md#tables)): choose **Table Column** and the
  column, such as `Screws.Size`. The Possible Values cell then shows the
  column with its values (`Screws.Size: M3, M4, M5`). A text option takes
  a text column, a number option a number column. When you edit the
  table (or import it from CSV) and the option's value is no longer in
  the column, MitCad adjusts the option to the nearest value (for a text,
  to the default row's value or the column's first), and the status bar
  says so.
- **Value** is the option's current value: it changes with every choice
  in the Configuration bar, a row you apply and an automatic adjustment.
  Double-click it to type another value; MitCad checks it against the
  rules as a choice in the bar. **Comment** is the parameter's comment.
- **By Formula** marks an option whose value is calculated from its
  expression, a formula of other parameters. Its Value is the calculated
  value, with the expression in the cell's tooltip; you change the
  expression in Edit Parameters, not here. No chooser sets such an
  option, and MitCad never adjusts it; the Configuration bar shows its
  value only.

#### Rows

- **Generate Rows from Table…** adds a row for each value of a table's key
  column, named by the value, that sets an option to it: choose the table,
  its **Key column** and the **Option** (an option, or a user parameter
  that becomes one), and click **Generate**. MitCad offers first the
  column that an option's values come from, and that option. Under
  **Columns** the table's other columns are checked: each becomes a
  parameter column of the rows (see [Only the listed
  rows](#only-the-listed-rows)); uncheck them all to set the key only.
  Running it again after the table changed updates the rows of the same
  name instead of adding them twice, and keeps what you typed in them. It
  is one step to undo.
- **Import CSV…** fills the rows from a CSV file and **Export CSV…** writes
  them to one (see [Only the listed rows](#only-the-listed-rows)).
- **Copy and paste.** Select a block of cells (drag, or Shift+click) and
  press Ctrl+C to copy it as a spreadsheet does; click a cell and press
  Ctrl+V to paste a block copied here or in a spreadsheet, with its top
  left cell there. Rows are added below the last when the block needs
  them. **Delete** empties the selected cells (a row's name stays). A paste
  or a Delete is one step to undo; when MitCad refuses it, the pasted
  cells stay in red with the reason.
- **Delete Row** deletes the selected row. **Apply** sets the options to
  the selected row's values; when MitCad adjusts other options to the
  rules, the line under the tabs and the status bar say so.
- **Only these rows** allows only the combinations listed in the Rows tab
  (see [Only the listed rows](#only-the-listed-rows)).

#### Rules

The list on the left has each rule's name, a check that turns it on or
off, and a warning mark with the reason in its tooltip. **Duplicate**
copies the selected rule and **Delete** removes it. Double-click a name,
or press F2, to rename the rule.

**Add** opens a menu of ready-made rules. Each one but the empty rule is
complete at once, filled in from your options, and saved, and its name
says what it does; you then change its values. For the shelf:

- **Limit a range when…**: `when Color == 'Black'` / `then Length max
  2000 mm`, named *Limit Length when Color is Black*. It needs an option
  that is a number.
- **Allow only some values when…**: `when Color == 'Black'` / `then Length
  only 300 mm`.
- **Forbid a combination…**: `when and(Color == 'Black'; Length == 300 mm)`
  / `then forbid: Black with 300 mm is not made`.
- **Only the combinations of a table…**: `then combination in table Made
  (Color = Color, Length = Length)`. It needs a table in the design.
- **Empty rule**: a rule with nothing in it, to write yourself.

Type the new rule's name at once, or press Esc to keep the one it got.

**The text** under the blocks is the quickest way to write a rule (Alt+T
goes to it). It has a line per part: `when` and a condition, or `always`
(or no first line) for a rule that always applies; a `then` line for each
action; and `else` lines for the actions when the condition does not
hold. A condition compares options and other parameters: `Color ==
'Black'`, `Length > 1000 mm`, `and(Color == 'Black'; Length > 1000 mm)`,
`or(…)`, `not(…)`. The actions are, for example:

| Line | What it does |
|---|---|
| `then Length max 1000 mm` | at most 1000 mm (also `min` and `step`) |
| `then Color only 'Black'; 'White'` | allows only the values listed (also written `allow only`) |
| `then Color not 'Red'` | allows all but the values listed (also written `exclude`) |
| `then require Depth >= Length / 4: the shelf is too shallow` | the combination must meet the condition, else the message shows |
| `then forbid: Red is not made in XL` | the combination is refused with the message |
| `then warn: a wall this thin may break` | the combination is allowed, and the message shows as a warning |
| `then combination in table Made (Color = Color, Length = Length)` | the options must be a row of the table Made |

Write a text in quotes (`'Black'`) and a length or an angle with its unit
(`1000 mm`). **Enter** saves the rule, **Shift+Enter** starts a new line,
**Esc** brings back the saved text, and leaving the text saves it too. A
line that cannot be read is marked, the line under the blocks says where
and why, and nothing is saved until you correct it. An empty rule's text
shows an example made from your options.

**The blocks** show the same rule, built from a palette of four groups.
**Rule**: *when … then* gives the rule a condition, *then (always)* takes
it away, and *else* adds actions for when the condition does not hold.
**Logic**: *and*, *or*, *not*, *compare* (=, ≠, <, ≤, >, ≥) and *is one
of*. **Values**: an *option* or another *parameter*, a *number with unit*,
a *text*, a *table column* and a *formula*. **Actions**: *allow only*,
*exclude*, *min*, *max*, *step*, *require*, *forbid*, *combination in
table* and *warn*. Hover over a block to see what it does, with an example, such as
*max*: "Limits an option's largest value. Example: Length max 1000 mm."
An action comes with its values filled in from your options (*max* with
the option's largest value, *allow only* with its first value), so the
rule is complete and saved at once; change the value afterwards.

- Drag a block from the palette onto the rule. The place where it would
  go lights up on the way: a value or logic block fits only an empty
  place (or replaces a value), an action only between or after the
  actions of *then* or *else*. Drag a block within the rule to move it, or
  onto the palette to delete it.
- A new name, number or text block asks for its value at once; Enter
  confirms it and Esc cancels. Double-click a block (or click a field,
  such as an action's option or a comparison's operator) to change it. A
  formula block opens the **Formula Editor**; any part of a condition that
  has no block of its own is shown as a formula block, so every rule
  opens and nothing is lost.
- *Combination in table* asks for the table's name (MitCad completes the
  names of the design's tables); each option is then matched to the
  table's column of the same name. Click its columns to choose another
  column for an option. With a table Made of colors and lengths, only
  the combinations it lists are allowed, and each chooser offers only
  what the rows allow with the options before it.
- An edit in the blocks rewrites the text, and the text rewrites the
  blocks.

A rule with an empty (dashed) place, or an *else* without an action, is
not saved yet: the list marks it, and the line under the rule says, for
example, "Rule 1 and Rule 2 are not saved yet: fill their dashed
places." Hover over a dashed place to see what goes there: *Choose an
option*, *Enter a value*, *Add a condition* or *Add an action*. The rule
is saved as soon as it is complete; Ctrl+Z in the tab takes back such
changes one by one.

Rules can also be set with the `set_configurations` command (from an AI
assistant over MCP, or with `mitcad-cli run`).

#### Options in Edit Parameters

In **Edit Parameters**, an option has the configurations icon before
its name, and its tooltip says that it is an option (and whether it is by
formula). When rules restrict an option's allowed values now, the
restricted minimum, maximum and step show in gray in the **Min**, **Max**
and **Step** columns, as a feature's own limits do, and their tooltips
name the rules. A value that you type there for an option goes through the
same rules as a chooser.

#### The Configuration bar

The bar is a panel of its own on the left, between the Projects panel and
the browser, and shows while the design has options or rows. Collapse it
with its arrow; MitCad remembers that. Its first box, **Preset**, chooses
a row that fills in the options (**Custom** when they match none). With
**Only these rows**, choosing the options chooses the row, which the bar
shows under the choosers, by its designation or its name; a **Row** box
is there only when the options cannot tell the rows apart. In the
Options tab, an option without values of its own shows *the rows'
values* there. When the design has published parameters (its form), the
panel shows that form instead, with its sections, help and the preset or
row, and the **Published Parameters** card is not shown meanwhile: one
card, not two. Below the box is a chooser for each option, in the options' order: a list
for an option with a list of values, a field and a slider for a range, a
field for a free option, and the value only for an option by formula
(its expression in the tooltip). The choosers offer only the allowed
values; when a rule narrows a range, the slider ends at the new limit.

### How MitCad applies rules

**Rules only narrow.** A rule takes values away or refuses a
combination; it never sets a computed parameter. An option's allowed
values are its possible values less what every rule that applies now
takes away, so the order of the rules does not matter, and two rules
cannot fight over a value. Computed values come from expressions (`if`,
lookups in tables).

**The options' order.** When you change an option (or a row, a parameter
that a condition uses, a table, or parameters from a CSV file), MitCad
checks the options in the Options tab's order and, when necessary,
adjusts the later ones to allowed values:

- An option keeps its value while it is still allowed.
- Otherwise MitCad adjusts it: a range to the nearest allowed value in its
  steps, a list of numbers to the nearest listed value, a list of texts
  to the default row's value when that is allowed, else to the first
  allowed value. When only one value is left, the option takes it.
- An option by formula is never adjusted; a rule that it breaks stays
  broken.

This is the options' order, not an order in which the rules run. The
change and its adjustments are one step to undo, and MitCad tells you
what it adjusted and why (*Length 1500 mm → 1000 mm: Black is short*).

**Refusals.** When a rule still fails after the adjustments (a *require*,
a *forbid*, a *combination in table*, or an option by formula), the change
is refused, and the message names the rule and gives its message.
Nothing changes.

**Where rules hold.** Everywhere a value is chosen: the Configuration
bar, the Configurations window's rows, Edit Parameters, a CSV import,
applying a row, inserting a component from a library, the Build tab's
components, and the commands (MCP, `mitcad-cli`). An inserted component
whose option is bound to the parent design's parameters and breaks one of
the component's rules gets an error status that names the rule; the
parent's change is not refused.

#### Only the listed rows

**Only these rows** (in the Rows tab) allows only the combinations listed
in the Rows tab, as a table of sizes does: a screw comes only in the sizes
listed. A choice that is no listed row is then adjusted to one, and the
notice names *Only these rows*. While it is on, the Rules tab says "Only
these rows is on: only the combinations listed in the Rows tab are
allowed, so rules are not needed." With it off (the default), a
combination must still keep to the options' possible values and the
rules, and a row is a saved combination for a quick choice and the bill
of materials.

**Parameter columns.** With Only these rows on, the rows can set other
parameters as well as the options: these are the parameter columns, after
the options' columns in the Rows tab. A parameter column's parameter is
not an option: nobody chooses it, the row sets it. A library screw is an
example: its option Size chooses the row, and the row sets the columns d,
P, s and k (the diameter, the pitch, the width across flats and the head
height), which the screw's features use.

| Name | Size | d | P | s | k |
|---|---|---|---|---|---|
| M4 | M4 | 4 mm | 0.7 mm | 7 mm | 2.8 mm |
| M5 | M5 | 5 mm | 0.8 mm | 8 mm | 3.5 mm |
| M6 | M6 | 6 mm | 1 mm | 10 mm | 4 mm |

**Filling the table from a CSV file or a table.** A table of sizes
usually exists already, in a standard or a spreadsheet. Bring it in whole
instead of typing it cell by cell:

- **Import CSV…** (in the Rows tab) reads a CSV file with a header line,
  as a spreadsheet saves one: `size,d [mm],P [mm],s [mm],k [mm]`, then a
  line per size. The first column is the option that chooses the row (the
  key, Size here); every other column sets the parameter of its name, and
  the columns `Name`, `Designation`, `Part Number` and `Supplier URL` fill
  those fields of the rows. Units in brackets are optional (`5` in an `mm`
  column is 5 mm; without a unit the column takes the unit of its cells),
  a decimal comma is read as a point, and a parameter's cell may be a formula
  (`d * 0.6`). Parameters the design does not have yet are made, with the
  column's unit. A preview shows what each column becomes (the key option,
  a parameter column, a new parameter), the rows that are added and those
  that are updated, and any cell or value that MitCad refuses, which you
  correct in the file first. **Import** fills the rows as one step to undo:
  a row of the same name is updated, a new size is added, and rows the file
  does not have are kept. Only these rows turns on when the file sets
  parameters besides the options. **Export CSV…** writes
  the rows in the same form, so you can edit them in a spreadsheet and
  import them again.
- **Generate Rows from Table…** does the same from a table of the design
  (Edit Parameters, Tables, where **Import CSV…** brings a CSV in as a
  table): choose the table and its key column, and keep the other columns
  checked. Each row then sets those parameters to the values of its size.
- **Copy and paste** a block from a spreadsheet into the Rows sheet: click
  the top left cell and press Ctrl+V.

Then choosing a size on the Configuration bar sets every parameter column
to that size's values, and the design follows.

- **Add Option…** works with Only these rows and rows too: every row
  takes the parameter's current value, which you then change in each row.
  A parameter column chosen there becomes an option with its rows' values.
- **Add Column…** (in the Rows tab) chooses a user parameter that is no
  option, or **New Parameter** (a name, a unit and a value). Every row
  then sets it: each row's cell starts with the parameter's current value
  or expression, and you type a row's own value into its cell as into an
  option's. Only these rows turns on with the first column (without it,
  rows set options only); the window says so.
- **Remove Column** takes out the column of the selected cell (click a
  cell of the column first). The parameter stays, with the value it has.
- Each is one step to undo. **Apply** (or the Configuration bar's row)
  sets the row's options and its columns' values together.

**The other way: lookups.** A table in Edit Parameters with a formula
per parameter gives the same result: the option Size chooses the size, and
`d` is `XLOOKUP(Size; Screws.Size; Screws.d)` ([Tables](browser-timeline-and-parameters.md#tables)). Generate
Rows from Table… with every other column unchecked then makes a row per
size that sets only Size. Rows with parameter columns keep each size's
values in the Configurations window; a table with lookups keeps them in
one place that formulas share, and Only these rows can then stay off.
Both ways can live side by side in one design.

#### Check Rules

**Check Rules** (in the Rules tab) goes through the combinations of the
options and reports values that are never allowed, rules that never
apply, choices of earlier options that leave a later option no value,
rows that break a rule, and combinations that cannot be repaired. Up to 100 000
combinations are checked one by one; more are sampled, and the report
says so. With changes not saved yet, it says that the saved rules were
checked.

#### The keyboard

In the Rules tab, Alt+R goes to the list, Alt+A opens Add's templates,
Alt+U duplicates the selected rule, Alt+T goes to the rule's text and
Alt+K checks the rules. Alt+P goes to the palette, where the arrow keys or the first letters
choose a block and Enter puts it at the rule's focus (an empty place, or
after the focused action). Alt+B goes to the blocks: the arrow keys move
the focus, Enter edits it, Delete removes it, and the menu key or
Shift+F10 opens its menu (Edit, Edit as Formula…, Move Up, Move Down,
Delete; on the rule itself Add When, Apply Always, Add Else, Remove
Else).

In the Rows tab, Alt+I is Import CSV… and Alt+X Export CSV…. In the
sheet, Shift with the arrow keys or a click selects a block of cells,
Ctrl+C copies it, Ctrl+V pastes at the current cell and Delete empties
the selected cells. In Generate Rows from Table…, Alt+C goes to the
columns' checks, and Space checks or unchecks one.
