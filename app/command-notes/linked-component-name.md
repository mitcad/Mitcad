# The name of a linked component (mitcad#7917)

A component linked from a design file is called what the design is called,
until it is named in the assembly. The rule, its record and the commands:
[The names of linked
components](../../core/model-api/src/reference/linked-designs.md#the-names-of-linked-components).

**Component name in Design Properties**
(`browser/DesignPropertiesDialog.*`, the first row of Summary,
`designProperties_componentName`): the `design_properties` query's
`component_name`.

- Empty while the root has its default name; the placeholder is then the
  file's name, which the assemblies use.
- OK sends it as `component_name` with the summary's changed fields in one
  `set_design_summary`: one undo step, or none of them when the model
  refuses the name.
- A name another component of the design has keeps the dialog open with the
  reason below the field (`designProperties_nameProblem`); editing the field
  takes the reason away.
- Read-only where the summary is, and while a formula gives the name: the
  note then says to use Rename on the design's row in the Browser.
- The keyboard starts in Title, as before the field was added.

**Link › Use Source Name** in the Browser's menu of a linked component
(`BrowserController`, `MainWindow::useSourceName`): after Update All Links,
for a component whose `name_from` (`components` query,
`DocumentSnapshot::Component::nameFrom`) is `own` or `unknown`. Not there
for a component that follows its design, a circuit board, a library part or
a MitCad Cloud file the user has no access to. A refusal of the model shows
as any command's.

| Log line | When |
|---|---|
| `Design Properties set: Component name, Title` | OK, the changed fields in the dialog's order |
| `Design Properties: the component name is taken` | OK with another component's name; the dialog stays |
| `Use Source Name C2: Gearbox` | the component and its name now |

Tests: `app/tests/design_component_name.cpp` (the dialog's field),
`tools/ui-linked-component-name-test.sh` (the field, Update, Use Source Name
and opening again, Floating and Docked), and the model's
`linked_component_names_7917_tests.rs`.
