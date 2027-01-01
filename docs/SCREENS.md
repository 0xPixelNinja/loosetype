# Screens

Rules for every screen, dialog and menu. The shared components in `app/ui/kit` follow them, so use those first.

## Where things go
Take the first line that fits.

| What it is | Where it goes |
| --- | --- |
| On or off, or up to six short choices | On the row itself |
| An action on one item | An icon button if people use it daily, otherwise the "⋯" menu |
| A small choice whose effect should be visible at once | A popover |
| Typing, several fields or a long list | A dialog |
| Something that cannot be undone | A question dialog that starts on the safe button |
| Something that can be undone | Do it, then show a message with Undo |
| A place people return to | A page |

- A page has one main button.
- Nothing opens by itself, except setup and the bar.
- A dialog never opens on another dialog, except a question.
- Escape and a press outside close everything. In a question, Escape means Cancel and a press outside does nothing.
- A press outside also does nothing when it would lose typed text.
- When something closes, the focus returns to where it was.
- Buttons in a row show on pointing and on focus, keep their space and have a tooltip with their name. On a touch screen they always show. Nothing can be reached only by pointing.
- A disabled control says why in text.

## Words
Most words allowed, in English:

| Place | Words |
| --- | --- |
| Page name | 1 |
| Button, menu item, tooltip | 3 |
| Setting, message, title of an empty page | 4 |
| Dialog title, line on the bar | 5 |
| Setup title | 6 |
| Explanation under a name | 8 |
| Dialog text, setup text | 15 |

- An explanation adds a promise, a cost or a limit. If it only repeats the name, delete it.
- Use one word for each thing: dictation, dictionary, word, language, bar, shortcut.
- Say "you", use plain verbs and make the next step clear. No jokes, praise, emoji or exclamation marks.
- German and many other languages need about 40 percent more room. Never fit a width to the English text.

## Stays on the page
Never put these behind a menu or a dialog:
- switches
- short privacy promises
- Copy, play and search
- errors, next to what caused them
