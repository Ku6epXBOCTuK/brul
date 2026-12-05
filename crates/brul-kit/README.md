# Kit

Standard BRUL components: `Button`, `Card`, `Tooltip`, `Checkbox`, `Dialog`, and
`TextInput`.

Each file holds only classes. The application declares the palette in the root
window `<style>`. A component inherits that palette and reads `theme.surface`,
`theme.accent`, and the other keys. Kit files do not declare `theme` blocks. An
unknown key is a build error with the file and position.

```brul
<use>
    import Button from "brul:button";
    import Card from "brul:card";
    import Tooltip from "brul:tooltip";
    import Checkbox from "brul:checkbox";
    import Dialog from "brul:dialog";
    import TextInput from "brul:input";
</use>
```

`brul:` is a kit file name, not a path. The source is in `crates/brul-kit/kit/`
and is embedded in `brul-codegen` at build time.

```brul
Button (label: "Open", variant: "primary", on clicked: open) { }
Card {
    @slot(header) { Text (title) { "Title" } }
    Text { "Body" }
    @slot(footer) { Button (label: "Close", variant: "ghost") { } }
}
Tooltip (text: "Hint") { Text { "Hover" } }
Checkbox (label: "Remember", checked: always) { }
Dialog (open: shown, title: "Edit", on closed: finish) {
    TextInput (value: draft) { }
}
```

`Button` variants: `primary`, `secondary` (default), `ghost`. `Tooltip` draws a
bubble in flow, not above content.

`TextInput` lives in `brul-kit`; markup has no input widget. Its root is a
focusable `Canvas`. The `canvas_editor` attach owns the buffer, caret,
selection, and preedit and draws them through `PaintCtx::layout`.

Props: `value: String`, `mode: String` (`plain`, `mask`, `reverse`, `digest`,
`pin`). Events: `input(ev)`, `key(ev)`, `submit()`. The root has the class
`field`; component calls take no classes.

To change editing or rendering, copy `kit/input.brul` and `canvas_editor` in
`src/render.rs`. Masks, PIN, vim keymaps, and custom painters need no engine
change.

`Dialog` lives on a modal `Layer`. Its body is a slot. It has its own Cancel and
confirm buttons (`confirm`, default `Save`). A click on the scrim and Escape
close it. The caller owns visibility through `open`. `closed(result: Bool)`
reports `true` only on confirm. Tab does not leave an open dialog.

Kit classes can be overridden from the application. An
`override <Name> { .class { … } }` block in the root `<style>` appends rules
after the component rules, so the later declaration wins.
