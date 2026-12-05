# Kit

Standard BRUL components: `Button`, `Card`, `Tooltip`, `Checkbox`, `Dialog`, and
`TextInput`.

Each file holds only classes. The application declares the palette in the root
window `<style>`. A component inherits that palette and reads `theme.surface`,
`theme.accent`, and the other keys. Kit files do not declare `theme` blocks. An
unknown key is a build error with the file and position.

```brul
<use>
    import Button from "../crates/brul-kit/kit/button.brul";
    import Card from "../crates/brul-kit/kit/card.brul";
    import Tooltip from "../crates/brul-kit/kit/tooltip.brul";
    import Checkbox from "../crates/brul-kit/kit/checkbox.brul";
    import Dialog from "../crates/brul-kit/kit/dialog.brul";
    import TextInput from "../crates/brul-kit/kit/input.brul";
</use>
```

These are ordinary relative paths to `crates/brul-kit/kit/`. Codegen has no kit
prefix and reads only the file it is given.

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

Props: `value: String`. Events: `input(ev)`, `key(ev)`, `submit()`. The root has
the class `field`; component calls take no classes. There is no mode prop.

To change editing or rendering, write a local attach in the application. The
`vim_input`, `password_input`, and `pin_input` examples show one attach each.
They need no engine change.

`Dialog` lives on a modal `Layer`. Its body is a slot. It has its own Cancel and
confirm buttons (`confirm`, default `Save`). A click on the scrim and Escape
close it. The caller owns visibility through `open`. `closed(result: Bool)`
reports `true` only on confirm. Tab does not leave an open dialog.

Kit classes can be overridden from the application. An
`override <Name> { .class { … } }` block in the root `<style>` appends rules
after the component rules, so the later declaration wins.
