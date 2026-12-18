# pooka-annotate, the screenshot editor, in English (Fluent format; see LOCALES.md at the root of
# the repository).

title = Pooka – annotate { $name }

## Tools, and their help (tool tooltip, bottom bar)

tool-select = Select
tool-crop = Crop
tool-arrow = Arrow
tool-rect = Box
tool-highlight = Highlighter
tool-text = Text
tool-blur = Blur
tool-marker = Number
hint-select = Click: select an annotation · drag: move it · Del: delete it · double-click a text: edit it
hint-crop = Drag: the part to keep · click: keep the whole image
hint-arrow = Drag: from the tail of the arrow to its tip
hint-rect = Drag: the box
hint-highlight = Drag: the area to highlight
hint-text = Click: type, Enter to finish · click a text: edit it
hint-blur = Drag: the area to hide
hint-marker = Click: the next number (1, 2, 3…)

## Thickness, history, saving (tooltips of the toolbar icons)

size-thin = Thin line
size-medium = Medium line
size-thick = Thick line
undo = Undo
redo = Redo
copy = Copy
save-as = Save as…
png-filter = PNG image
# Suggested name for the annotated image; `stem`: the screenshot's name, without “.png”.
default-name = { $stem }_annotated
copied = Image copied to the clipboard.
saved = Saved: { $name }
failed = Failed: { $error }
unsaved-title = Unsaved annotations
unsaved-body = They have been neither saved nor copied.
close-anyway = Close without saving
keep-editing = Keep editing
usage = pooka-annotate: an image to annotate is expected.
cannot-open = Unreadable image: { $path } ({ $error })
