# Kit

`brul-kit` holds the hand-written text input engine used by the facade input
policies: `InputState`, `InputChange`, `emit_input`, `InputSnapshot`,
`InputPainter`, `TextCanvasPainter`, `CanvasEditor`, and `canvas_editor`.

The editor owns the buffer, caret, selection, and preedit. It draws through
`PaintCtx::layout`. The root is a focusable `Canvas`, so markup has no input
widget.

The `.brul` kit components and their generated views are parked with the emitter
until the hand-written references share one structure.
