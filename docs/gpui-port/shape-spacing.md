# Shape and spacing: option B "concentric soft"

The user picked option B on 2026-12-13 from four options (A one radius 8, B concentric soft,
C pill, D square Win11). It replaces every one-off corner and gap in the GPUI build.
The user's complaint that started it: on the "What should I call you" card the gaps from text
to text and from text to the card edge were uneven, the card was too dense, and corners of
things shown side by side did not match.

## Corners

Outer corner = inner corner + the space between them, so nested corners stay parallel.

| Token | Value | Used for |
|---|---|---|
| `tokens::radius::SURFACE`, `look::CARD_RADIUS` | 16 | cards: notices, name card, dialogs, modals, settings groups, command palette, new tab page cards, the main panel corner beside the sidebar |
| `tokens::radius::OVERLAY`, `look::MENU_RADIUS` | 12 | menus, dropdowns, popovers (gpui-component `radius_lg`) |
| `tokens::radius::CONTROL`, `look::BLOCK_RADIUS` | 10 | buttons, inputs, selects, chips, pebbles, tabs, sidebar nav rows, segmented controls (gpui-component `radius`) |
| `tokens::radius::ITEM`, `look::ITEM_RADIUS` | 8 | rows inside a menu, popover or list card (a 12 overlay with a 4 inset), tooltips |
| `tokens::radius::CHIP` | 6 | key caps, small marks inside a control |
| `rounded_full()` | pill | dots, switches, scrollbars, count badges, progress bars |

Rules:
1. Never write a corner number at a call site. Use the token, or `look::block_radius()`,
   `look::card_radius()`, `look::item_radius()`, `cx.theme().radius`, `cx.theme().radius_lg`.
2. Things of the same kind shown together use the same token. A selected row and its list's
   hover row use the same radius.
3. A child placed flush in its parent's corner takes the parent's corner on that side only
   (`rounded_t`, `rounded_tl`). A child inset by `d` takes `parent - d`, rounded to the table.
4. Thin decorative marks (1 to 3 px bars, carets, focus underlines) may keep 1 or 2 px; say so in
   a comment.
5. A block under 28 px high takes `CHIP` (6, `look::small_radius()`): at 10 it turns into a pill.
6. Corners are smooth: the curve starts 1.5 radii from the corner and tightens gradually, with
   the same diagonal point as the circle. `third_party/gpui_windows` draws every quad that way,
   so a call site only gives the radius. Pills and dots stay exact circles.
7. The terminal card radius is theme geometry (`PaneCardStyle`); leave it to the theme.

## Spacing

4 px grid: 4, 8, 12, 16, 20, 24, 32 (`tokens::space::XXS, XS, S, M, CARD, L, XL`).

| What | Value |
|---|---|
| Card padding (notice, dialog, name card, popover with text) | 20 on all four sides (`look::CARD_PAD`) |
| Settings group: row padding | 16 top and bottom, 20 left and right |
| Settings group title to its box | 12 |
| Between settings groups | 24 to 32 |
| Card title row to the next block | 12 (`look::TITLE_GAP`) |
| Between blocks in a card (text, field, button row) | 16 (`look::BLOCK_GAP`) |
| Menu: inset from its edge to the rows | 4 (`tokens::space::INSET`) |
| Menu row | 32 to 34 high, 10 left and right, icon column 16 wide always reserved, 10 from icon to text |
| Menu separator | full menu width, 4 above and below |
| Buttons side by side | 8 apart |
| Icon to its label | 8 (small, inline) or 10 (row icons) |
| Sidebar padding | 12 to 16 from the panel edge; rows 32 to 34 high |
| Text line height | 20 for 13 to 14 px text, 18 for 12 px secondary text |

Rules:
1. Same gap on all sides of a card. Never pad the top differently from the bottom unless a
   header bar sits there.
2. Text and icons are centred by `items_center` alone. The renderer centres a proportional
   font on its capitals, not on its line box, so never nudge a label or an icon with `top(...)`.
   Text of several lines with an icon: centre the icon on the first text line (icon box as tall as
   the line height, `items_start` on the row), not on the whole block.
3. In a list or menu, if any row has an icon, every row reserves the icon column, so text
   starts at one x.
4. Prefer fewer, larger steps: if two gaps differ by 2 px, make them equal.
5. Floating layers (notices) must not cover the pane's bottom button row.

## Notices

Build every notice with `look::notice_body(kind, title, cx)`, then `.child(...)` for a field
or text (`look::notice_text`), then `look::notice_actions()` with default size buttons.
`toast.rs::push_with_duration` applies `look::notice_shape` (radius 16, padding 20). Do not use
`Notification::info(text)` or `.title()` / `.message()`: the component pins its icon at
18 px from the top and indents 24 px, which only fits its own 14 px padding.
