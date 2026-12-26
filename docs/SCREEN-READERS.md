# Screen-reader and input-method checks by hand

CI checks the accessibility trees and replays input-method events. It cannot
hear a screen reader or run a real input method. This is the list to work
through by hand.

**Nothing here has been run yet.** Fill in the result (`pass`, `fail` or
`skipped`), then the date, build and versions below each table. Write what you
heard for every `fail`.

The text blocks are on the rich-text card. Press `8`, or choose Text in the
Navigate menu or the card menu.

## Windows: Narrator and NVDA

The menu bar and the text ranges are new in the UI Automation tree. CI run
51724619659 (commit 846c61e) judged them on Windows: `scripts/windows-uia.ps1`
passed 20 of 20. It finds one UIA MenuBar with File, Edit, View, Navigate and
Pen, expands and collapses each through ExpandCollapse, compares every row's
name, check state and enabled state with the native menu, and runs rows
through Invoke, Toggle and SelectionItem. It also finds a text block whose
Text pattern equals its Value, reads the caret (0 after focus, 2 after two
Right presses) and reads the whole sentence after Ctrl+A. CI run 51978777137
(commit 936ce88, 34 of 34) also judged the open native menus: in the View and
Pen menus and the context menu, a native UIA client gets a focus event for
each highlighted row, with its name, shortcut and enabled state. The check
mark is there only as an MSAA state ([KNOWN-GAPS.md](KNOWN-GAPS.md)). Those are
automated checks, not screen-reader results, so check these rows first.
**Narrator and NVDA by hand: pending.**

| # | Do | Expect | Narrator | NVDA |
| --- | --- | --- | --- | --- |
| W1 | Start the app, or move to its window with Alt+Tab | The window title, then the chart document | | |
| W2 | Move item by item with the screen reader's own keys | Title heading, lyric lines and their words, the cards, in reading order | | |
| W3 | On a lyric word, use the screen reader's "activate" command | The word is selected on screen and announced as selected | | |
| W4 | Move item by item to the menu bar | "File", "Edit", "View", "Navigate" and "Pen", each a menu item that is collapsed | | |
| W5 | Activate "View" there, then move into it | It is expanded; its rows are read with check mark. The shortcut may not be read ([KNOWN-GAPS.md](KNOWN-GAPS.md)) | | |
| W6 | Activate a row with a check mark, then open the menu again | The command ran and the check mark changed | | |
| W7 | Press F10, then use the arrow keys and Enter | Each menu and row is read, with its shortcut, as the arrows move, and the command runs. Note whether check marks are read ([KNOWN-GAPS.md](KNOWN-GAPS.md)) | | |
| W8 | Press Shift+F10 | The context menu's rows are read as the arrows move | | |
| W9 | Put the caret in a text block and press Left and Right | Each character is read, once | | |
| W10 | Ctrl+Left and Ctrl+Right, then Up and Down | The word, then the line, at the caret is read | | |
| W11 | Hold Shift with the arrow keys | The newly selected text is read | | |
| W12 | Use "read current line" and "read selection" | The right text; the highlight or magnifier follows the caret | | |
| W13 | In a right-to-left line, move by character | Letters are read in text order | | |
| W14 | Ctrl+N, then Alt+Tab between the windows | Both windows are read; focus is where it was | | |

Date, build, Windows, Narrator and NVDA versions:

## macOS: VoiceOver

| # | Do | Expect | Result |
| --- | --- | --- | --- |
| M1 | Turn on VoiceOver with the app in front | The window, then "Chord chart", a document, with its zoom | |
| M2 | VO+arrow keys through the chart | Headings, lines, words, figures, in reading order | |
| M3 | Rotor, Headings | The chart's title and sections | |
| M4 | VO+Space on a lyric word | The word is selected | |
| M5 | Move the caret by character, word and line in a text block | What the caret passes is read | |
| M6 | Select with Shift and the arrow keys | The selection is read | |
| M7 | Open the menus and the toolbar | Names, shortcuts and check marks are read | |

Date, build, macOS version:

## iPad: VoiceOver

| # | Do | Expect | Result |
| --- | --- | --- | --- |
| I1 | Swipe right through the chart | Headings, words, figures and text blocks, in reading order | |
| I2 | Double-tap a word | The word is selected | |
| I3 | Swipe up and down on the document element | The zoom changes and is read | |
| I4 | Double-tap a text block | The keyboard appears; typed characters are read | |
| I5 | Go through the toolbar and the card menu | Every button has a name | |

Editing at the caret with VoiceOver (the rotor's Characters and Words) is a
known limit on iPad. Note what happens, but it is not a `fail`.

Date, build, iPadOS version:

## Linux: Orca on the GTK app

| # | Do | Expect | Result |
| --- | --- | --- | --- |
| L1 | Start Orca, then the app | The window title and the chart are read | |
| L2 | Tab through the header bar and into the chart | Every button and menu has a name | |
| L3 | Move through the chart with Orca's object navigation | Headings, lines and words, in reading order | |
| L4 | Move the caret in a text block by character, word and line | What the caret passes is read | |
| L5 | Select with Shift and the arrow keys | The selection is read | |

Date, build, distribution, Orca version:

## Web

Use one browser and screen reader per column: Chrome or Edge with NVDA, and
Safari with VoiceOver.

| # | Do | Expect | NVDA | VoiceOver |
| --- | --- | --- | --- | --- |
| B1 | Read the page from the top | The toolbar, then the chart's headings, lines and words, once each | | |
| B2 | Activate a word | The word is selected | | |
| B3 | Use every toolbar control | Names and pressed states are read | | |
| B4 | Focus a text block and type | It is a text box with its value; typing is read | | |
| B5 | Move the caret | The description names the caret and selection in words. Reading by character may not work ([KNOWN-GAPS.md](KNOWN-GAPS.md)) | | |

Date, build, browser and screen-reader versions:

## Input methods and the on-screen keyboard

Any input method for Japanese, Chinese or Korean will do. On each host, put
the caret in the middle of a text block first.

| # | Do | Expect | Windows | macOS | iPad | Linux (GTK) | Web |
| --- | --- | --- | --- | --- | --- | --- | --- |
| T1 | Type a few syllables without committing | Underlined text at the caret; the rest of the line moves aside | | | | | |
| T2 | Look at the candidate window | Beside the composed text, also after a zoom, a pan and a window move | | | | | |
| T3 | Choose a candidate | It replaces the composed text once, with no copy left behind | | | | | |
| T4 | Compose, then press Escape | The composed text goes; the original text is intact | | | | | |
| T5 | Compose over a selection, then commit | The selection is replaced | | | | | |
| T6 | Compose, then click elsewhere in the text | The composed text stays and the caret moves | | | | | |
| T7 | Click outside the text, then press `g` | The chart's shortcut runs and nothing is composed | | | | | |
| T8 | Type an accent with a dead key (Mac: also hold down `e`) | One accented letter | | | | | |
| T9 | Dictate a sentence | The words appear at the caret | | | | | |

iPad only:

| # | Do | Expect | Result |
| --- | --- | --- | --- |
| K1 | Tap a text block | The on-screen keyboard appears and the edited line stays visible above it | |
| K2 | Type, use autocorrect, then hold Backspace | The text follows; nothing is typed twice | |
| K3 | Dismiss the keyboard, then tap the text | It goes and comes back | |
| K4 | Hold an arrow key and Backspace on a hardware keyboard | Note whether they repeat | |
| K5 | Tap outside the text | The keyboard goes | |

Date, build, input method per host:
