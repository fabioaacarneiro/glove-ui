# The `.gform` format: screens of Glove apps

A `.gform` file is one screen of an app, written in XML. The app loads it with
`glove_ui::form::Form` and talks to its components by their ids. Glove Forms (`gforms`) and the
Design tab of Glove Code draw the screen and write the file for you. You can also write it by
hand: both ways give the same file.

The layout engine is the `glove-layout` crate. It works like the layouts of Android:
- `<constraints>` is the ConstraintLayout;
- `<column>` and `<row>` are the LinearLayout;
- `<stack>` is the FrameLayout;
- `<grid>` is a GridLayout of label/field rows;
- `<scroll>` is the ScrollView.

The same file adapts to the size of the window. Each component is placed by **rules**, not by
fixed coordinates.

> **English is the base.** The tags, attributes and values are English. The first screens of
> Glove were written in Portuguese (`<tela>`, `<botao texto="…">`, `margem-topo`, `pai.topo`).
> Those names are still read as **aliases**, so old files keep loading. When the designer
> changes such a file, it keeps the names that are already there and writes new attributes in
> English. To convert a file once, run `tools/gform-en.py file.gform` (in glove-ui).

---

## 1. A first screen

```xml
<screen title="Sign in" width="420" height="300" min-width="320" min-height="260" padding="0">
  <constraints width="fill" height="fill">
    <title  id="logo" text="Glove" top="parent.top" start="parent.start" end="parent.end" margin-top="24"/>
    <field  id="user" width="match" top="logo.bottom" start="parent.start" end="parent.end"
            margin-top="24" margin-start="24" margin-end="24"/>
    <password id="pass" width="match" top="user.bottom" start="user.start" end="user.end" margin-top="12"/>
    <label  id="forgot" text="Forgot the password?" top="pass.bottom" end="pass.end" margin-top="8"/>
    <button id="cancel" text="Cancel" bottom="parent.bottom" end="enter.start" margin-end="8" margin-bottom="24"/>
    <button id="enter"  text="Enter" default="yes" bottom="parent.bottom" end="parent.end" margin-end="24" margin-bottom="24"/>
  </constraints>
</screen>
```

Each rule here reads as plain English:
- **Logo:** its top goes on the top of the parent. It is held between the start and the end, so
  it is centered.
- **Fields:** they stretch between the two sides (`width="match"`), one below the other.
- **Buttons:** they stay in the bottom right corner at any size of the window.

The Rust side:

```rust
let mut screen = Form::load("screens/main.gform")?;
// each frame:
screen.show(ui);
if screen.clicked("enter") { login(screen.text("user"), screen.text("pass")); }
screen.set_text("forgot", "Ask the administrator");
```

---

## 2. The root: `<screen>`

| Attribute | Value | Meaning |
|---|---|---|
| `title` | text | The title of the window (`Form::title()`). |
| `width`, `height` | number | The size of the window when it opens (`Form::window().size`). |
| `min-width`, `min-height` | number | The smallest size of the window (`Form::window().min`). |
| `resizable` | `yes` / `no` | Whether the window can change size (default `yes`). |
| `look` | `classic` / `modern` / `modern-dark` | The look of Glove the screen is made for, in an app with a screen for each look. The designer of Glove Forms and Glove Code shows the screen in that look, whatever the look of the editor. Without it, the screen follows the look in use. |
| `resize` | `layout`, `scale` | What happens when the window changes size (default `layout`). `layout`: the rules place the components again (an anchor to the end follows the end, a `match` widens). `scale`: the screen is laid out at its `width` × `height` and drawn larger or smaller with the window, all of it by the same factor (keys, letters, margins), in the middle; the background of the screen fills the rest. For a screen with a look of its own, like a calculator. |
| `padding` | number | The space between the edge of the window and the content (default **20**). `0` lets a `<constraints>` reach the edge. |
| `<variant>` children | — | Other values for other sizes (§10). |
| `spacing` | number | The space between the children, one below the other (default 8). |

A window with `resizable="no"` keeps the size of the file. In the designer it is shown at that
size, and its corner cannot be dragged. With `resize="scale"`, the designer shows the screen
growing as its corner is dragged, as the app will.

`<screen>` lays its children out as a column. To place them by rules, put a
`<constraints width="fill" height="fill">` inside it.

Opening the window from the file:

```rust
let win = screen.window();
let opts = WindowOptions {
    title: screen.title().into(),
    app_id: "app.example".into(),
    size: win.size.map_or((460, 360), |(w, h)| (w as u32, h as u32)),
    fixed: !win.resizable,
    min_size: win.min.map(|(w, h)| (w as u32, h as u32)),
};
```

---

## 3. Attributes every component has

| Attribute | Value | Meaning |
|---|---|---|
| `id` | name | How the code and the rules find the component. Unique in the file. |
| `visible` | `yes`, `invisible`, `gone` | `invisible` keeps its space; `gone` takes it out (the rules that pointed to it use its `gone-margin-*`). |
| `enabled` | `yes` / `no` | Disabled: drawn faded, no clicks. |
| `tooltip` | text | Shown when the mouse rests on it. |
| `width`, `height` | see §4 | The size. |
| `class` | names, separated by spaces | The classes of the `<style>` rules it takes (§11c). |
| `min-width`, `max-width`, `min-height`, `max-height` | number | Limits for any size mode. |
| `margin`, `margin-h`, `margin-v`, `margin-top`, `margin-bottom`, `margin-start`, `margin-end`, `margin-left`, `margin-right` | number | Space **outside** the component. The more specific one wins (`margin-top` over `margin-v` over `margin`). |
| `padding`, `padding-h`, `padding-v`, `padding-top`, … | number | Space **inside** a container, between its edge and its children. |

`start` and `end` follow the direction of the language. In a right-to-left language, `start` is
the right side. `left` and `right` never flip: use them only when the side must not depend on
the language.

## 4. Sizes

`width` and `height` take:

| Value | Name in Android | Meaning |
|---|---|---|
| `120` | fixed dp | Exactly 120 points. |
| `wrap` (or no attribute) | `wrap_content` | As big as the content (the text of a button, the children of a container). |
| `fill` (or `*`) | `match_parent` | All the space of the parent, minus the padding and the margins. |
| `match` | `0dp` / match constraint | In a `<constraints>`: the space **between its two anchors** on that axis. This is what makes a field stretch between two other components. |
| `40%` | percent | A part of the parent's space. |

In a `<column>` or `<row>`, `weight` shares the space left over (see §6).

---

## 5. `<constraints>`: placing by rules

A child of `<constraints>` is placed by **anchors**. An anchor holds one of its sides to a side of
the parent, of a sibling or of a guide.

### 5.1 Anchors

| Attribute | Value |
|---|---|
| `top`, `bottom` | `parent.top`, `parent.bottom`, `ID.top`, `ID.bottom` |
| `start`, `end` (`left`, `right`) | `parent.start`, `parent.end`, `ID.start`, `ID.end` |
| `baseline` | `ID`: the baseline of my text on the baseline of the text of `ID` (a label beside a field). |

The side after the dot can be left out: `top="logo"` means `logo.top`.

**`parent` and the padding.** `parent.start` is the inner edge of the `<constraints>`: its edge
minus its `padding`. With `padding="20"`, a component at `start="parent.start"` and no margin
still sits 20 from the window. The Android way is a `<constraints>` with no padding and a
margin on each component, so the edge of the parent is the edge of the window. New screens are
made that way. In the designer, the padding band is shaded green with its value, and
**Organize ▸ Remove the padding** moves the padding into the margins of the children held to
the parent: nothing moves on the screen, and from then on the rules go to the window edge.

- **One anchor on an axis:** the component sits there, moved by its margin.
  `top="logo.bottom" margin-top="12"` means "12 below the logo".
- **Two anchors on an axis** (`start` and `end`): the component is held between them.
  - With `width="match"` it fills the space between them.
  - With any other width it is centered between them. `bias-h` moves it: `0` is the start side,
    `1` is the end side, `0.5` is the middle (the default).
- **No anchor on an axis:** the component goes to the start (or to the top), and the designer
  shows a warning. Use **Infer rules** or **Fix** to add the anchors.

A rule that goes in a circle (A below B, and B below A) is reported as a problem. The
components of the circle are placed at the start.

### 5.2 Bias

| Attribute | Value | Meaning |
|---|---|---|
| `bias-h` | `0`…`1` | Where between the start and the end anchors. |
| `bias-v` | `0`…`1` | Where between the top and the bottom anchors. |

### 5.3 Margins when a target is gone

`gone-margin-top`, `gone-margin-bottom`, `gone-margin-start`, `gone-margin-end`: the margin used
when the component the anchor points to is `visible="gone"`.

### 5.4 Chains

Components anchored to each other in both directions form a **chain**: A.end → B.start and
B.start → A.end. The first component of the chain says how the chain is spread:

| `chain-h` / `chain-v` | Meaning |
|---|---|
| `spread` (default) | The free space is shared equally, including the edges. |
| `spread-inside` | The first and the last touch the edges; the space is shared between them. |
| `packed` | Together in the middle (moved by the `bias` of the first one). |

With `width="match"`, `weight-h` (or `weight-v`) shares the space by weight, as in Android.

```xml
<button id="a" text="One"   start="parent.start" end="b.start" chain-h="spread"/>
<button id="b" text="Two"   start="a.end"        end="c.start"/>
<button id="c" text="Three" start="b.end"        end="parent.end"/>
```

### 5.5 Ratio

`ratio="16:9"` (or `ratio="1.5"`): with one size `match` (or fixed) and the other `match`, the
second one follows the ratio. Use it for pictures and previews.

### 5.6 Circle

`circle="ID" radius="80" angle="45"`: the center of the component goes on a circle around the
center of `ID` (`angle` in degrees, 0 is up, clockwise).

### 5.7 Helpers: guides, barriers, groups, flows

They are not drawn in the app. They only help the rules.

```xml
<guide id="mid" orientation="vertical" position="50%"/>
<guide id="left-col" orientation="vertical" position="120"/>
<guide id="from-bottom" orientation="horizontal" position="-48"/>
```

`position` takes a number from the start (or the top), a negative number from the end (or the
bottom), or a percent. Anchors point to a guide by its id: `start="mid"`.

```xml
<barrier id="labels-end" side="end" ids="name-label,email-label"/>
<field id="name" start="labels-end.end" margin-start="8" …/>
```

A **barrier** sits on the farthest side of a set of components. Above, the fields start after
the longest label, whatever the language.

```xml
<group id="advanced" ids="advanced1,advanced2" visible="gone"/>
```

A **group** shows or hides several components at once
(`screen.set("advanced", "visible", "yes")`).

```xml
<flow ids="tag1,tag2,tag3,tag4" wrap="yes" spacing="8" top="title.bottom" start="parent.start" end="parent.end" width="match"/>
```

A **flow** lays out the listed components one after the other. With `wrap="yes"`, they go to a
new line when there is no room, like words in a paragraph.

---

## 6. `<column>` and `<row>`: one after the other

```xml
<row spacing="8" width="fill" gravity="center-v">
  <field id="search" weight="1"/>
  <button id="go" text="Search"/>
</row>
```

| Attribute | On | Meaning |
|---|---|---|
| `spacing` | container | Space between the children (default 8). |
| `gravity` | container | Where the children go in the free space: `start`, `end`, `top`, `bottom`, `center`, `center-h`, `center-v`. Several values can be combined: `gravity="end bottom"`. |
| `weight` | child | Shares the space left over along the axis. `weight="1"` on one child makes it take all of it; `1` and `2` split it 1/3 and 2/3. |
| `align` | child | Its own place across the axis: `start`, `end`, `center`, `stretch`. |

## 7. `<grid>`: label and field rows

```xml
<grid columns="2" label-width="90" spacing="6">
  <label text="Name:"/>  <field id="name" width="240"/>
  <label text="Plan:"/>  <dropdown id="plan" items="Free|Pro"/>
</grid>
```

`columns` sets the number of columns, and `label-width` the width of the first column. A label
in the first column is aligned to the end, next to its field.

## 8. `<stack>`: one over the other

The children are drawn one over the other. Each one goes where its `align` (or the `gravity` of
the stack) says: `align="end bottom"` puts it in the bottom right corner. Use it for a badge on
a picture, or a button floating over a list.

## 9. `<panel>`, `<scroll>`, `<tabs>`

- **`<panel title="…">`** is a box with a title. Its children form a column, `padding`
  (default 12) is the space inside the box, and in a `<constraints>` the box fills the height
  the rules give it.
- **`<scroll height="200">`** scrolls its content. Add `direction="horizontal"` to scroll sideways.
- **`<tabs selected="0">`** holds only `<tab title="…">` children. One tab is shown at a time.

---

## 10. Variants: another layout for another size

The alternative layouts of Android (`layout-sw600dp`…), inside the same file. A `<variant>` goes
right inside `<screen>` and holds only `<set>` tags. Each `<set id="…">` changes attributes of
the component with that id **while the screen fits the variant**:

```xml
<screen title="Contacts" width="760" height="420" padding="0">
  <constraints width="fill" height="fill">
    <list  id="people" top="parent.top" bottom="parent.bottom" start="parent.start"
           width="220" height="match" margin="16"/>
    <panel id="detail" title="Detail" top="parent.top" bottom="parent.bottom"
           start="people.end" end="parent.end" width="match" height="match" margin="16"/>
  </constraints>
  <variant max-width="599">
    <set id="detail" visible="gone"/>
    <set id="people" start="parent.start" end="parent.end" width="match"/>
  </variant>
</screen>
```

| Attribute of `<variant>` | Holds when the screen is… |
|---|---|
| `min-width` | at least this wide |
| `max-width` | at most this wide |
| `min-height`, `max-height` | the same, for the height |

- Conditions combine: `min-width="600" max-width="839"` is the Medium class of Android.
- Several variants can hold at once. They apply in the order of the file, and a later one wins
  on the same attribute.
- The screen switches by itself when the window changes size; the app does nothing.
- `<set>` takes any attribute of any component, but not `id`, which names the target. An id
  that is not in the screen is an error when the file is read.
- `Form::variants()` gives the variants and the ones that hold now; `Form::variants_for(w, h)`
  gives the ones that would hold at a size.

In the designer, the bar over the screen shows which variant holds at the size of the preview.
**Organize ▸ Narrow screens (up to 599)** writes the `<set>` tags for you: hide the selection,
stretch it from edge to edge, or put it below the first one. The editing of the screen always
changes the base attributes, never the ones of a variant.

## 11. The components

| Tag | Own attributes | The code reads |
|---|---|---|
| `<title>` | `text`, `color` | — |
| `<label>` | `text`, `color`, `bold`, `size` | `text(id)` |
| `<small>` | `text`, `color` | — |
| `<paragraph>` | `text` (wraps) | — |
| `<button>` | `text`, `default="yes"` (the blue one: Enter clicks it) | `clicked(id)` |
| `<field>` | `value` | `text(id)`, `changed(id)` |
| `<password>` | `value` | `text(id)` |
| `<search>` | `value`, `placeholder` | `text(id)` |
| `<textarea>` | `value` | `text(id)` |
| `<output>` | `value` (the text at the start) | `text(id)`; the code fills it with `set_output(id, text)` |
| `<checkbox>` | `text`, `checked` | `checked(id)` |
| `<radio>` | `items="A\|B"`, `selected` | `selected(id)` |
| `<dropdown>` | `items`, `selected` | `selected(id)` |
| `<segmented>` | `selected`; its `<segment>`s (or `items`) | `selected(id)`, `changed(id)` |
| `<segment>` | `text` (and `id`, `enabled`, `tooltip`) | `clicked(id)` when it is chosen |
| `<slider>` | `min`, `max`, `value` | `value(id)` |
| `<list>` | `items`, `selected` | `selected(id)` |
| `<progress>` | `value` (0…1) | — |
| `<image>` | `src` (a picture file; relative: next to the screen) | the code can give it one with `set_image(id, bytes)` |
| `<icon>` | `name` (an app id, as `glove.Files`), `size` (48) | — |
| `<charmap>` | `range`, `font`, `cell` (34), `size`, `copy` (`double`, `no`) | its character: `@id`, `@id.code`, `@id.count` |
| `<glyph>` | `text` (one character), `font`, `size`, `lines` | — |
| `<keyboard>` | `layout` (`auto`, `br`, `us`), `target` (a field) | — |
| `<clock>` | `seconds`, `numbers` (`yes`/`no`) | — |
| `<separator>` | — | — |
| `<spacer>` | `size` | — |

**`<segmented>`.** A row of segments, one of them chosen, in the look of the tabs. Unlike
`<tabs>`, it holds no pages: the code shows what goes with each segment (the Network Utility
has seven tools over the same address field and output, so its tools are a `<segmented>` and
the code hides the options that are not of the tool chosen). Each segment is a `<segment>`
inside it, a component of its own: its id, its text, `enabled="no"` and a tooltip; the
designer selects it, and its properties are its own. (`items="A|B"` still works, for old
files.)

```xml
<segmented id="tabs" selected="0" top="parent.top" start="parent.start" end="parent.end" width="match">
  <segment id="tab-info" text="Info"/>
  <segment id="tab-ping" text="Ping"/>
</segmented>
```

**`<spacer>`.** A place: `size` (both sides), or its `width` and `height` (`fill` too). In a
`<constraints>` a margin does the same; the spacer is for the `<column>` and `<row>`. The
designer draws its frame dashed.

**Enter.** Enter (or the Enter of the keypad) clicks the first `default="yes"` button drawn,
as in a dialog: the address typed in a field runs what the field is for. It does not when the
key went to a `<textarea>` (a new line), a list, a menu or the options, nor to a button that is
off (`enabled="no"`) or gone.

**`<output>`.** The output of a command, as a ping or a build: monospace, read only, in the
colors of the list of the theme. It scrolls, and it follows the end while the user does not
scroll up; scrolled back to the end, it follows again. The code gives it the whole text at each
change, with `set_output(id, text)`: that does not lay the screen out again, so it can be called
at every frame (the same text changes nothing), and only the lines in view are drawn. A text
that does not start as the old one did, a new run, starts at the top and follows again.

```xml
<output id="log" width="match" height="match" top="bar.bottom" bottom="parent.bottom" …/>
```

```rust
form.set_output("log", &job.output());
```

**`<image>` and `<icon>`.** An `<image>` shows a picture whole, as big as its area allows, in
the middle of it, and in its own colors in the dark mode too. Its `src` is read once. A picture
the program decides while running (the About This Computer shows a notebook or a desktop by
what the machine is) goes in with `set_image(id, bytes)`, which wins over the `src`:

```rust
form.set_image("device", include_bytes!("../assets/notebook.png"));
```

An `<icon>` draws the icon of an app by its id, the one the dock and the menus show.

`color` takes `#rrggbb` or a color of the theme: `theme.accent`, `theme.text`,
`theme.text-dim`, `theme.separator`. With the theme colors, the screen follows the light and
dark modes.

## 11b. Menus: `<menubar>`

The menus of the app live in the menu bar of Glove, at the top of the screen. They are never
drawn inside the window. A screen describes them in one `<menubar>`, right inside `<screen>`:

```xml
<screen title="Notes">
  <menubar>
    <menu role="app">
      <item id="prefs" text="Preferences…" shortcut="Ctrl+,"/>
    </menu>
    <menu title="File">
      <item id="new" text="New" shortcut="Ctrl+N"/>
      <item id="open" text="Open…" shortcut="Ctrl+O"/>
      <separator/>
      <menu title="Open Recent">
        <item id="recent-1" text="list.txt"/>
      </menu>
      <separator/>
      <item id="save" text="Save" shortcut="Ctrl+S"/>
    </menu>
    <menu title="View">
      <item id="toolbar" text="Show Toolbar" checked="yes"/>
    </menu>
    <menu role="window">
      <item id="tile" text="Tile Side by Side"/>
    </menu>
  </menubar>
  …the components…
</screen>
```

| Tag | Goes in | Attributes |
|---|---|---|
| `<menubar>` | `<screen>` (one) | — |
| `<menu>` | `<menubar>` (a menu of the bar), or another `<menu>` (a submenu) | `title`, `role` (bar only), `id`, `visible`, `enabled` |
| `<item>` | `<menu>` | `text`, `id`, `shortcut`, `checked`, `visible`, `enabled` |
| `<separator/>` | `<menu>` | `visible` |

- **Order.** The order of the file is the order of the bar and of each menu.
- **Nesting.** A `<menu>` inside a `<menu>` is a submenu, shown with ▸.
- **The menus of Glove.** Glove always puts the menu with the name of the app (About, Hide,
  Quit) and Window (Minimize, Zoom, the windows). `role="app"` puts items in the first, between
  About and Hide. `role="window"` puts items in Window, after its own.
- **Marks.** `checked="yes"` or `checked="no"` makes an item with a mark. Choosing it changes
  the mark, and the code reads it with `checked(id)`.
- **Shortcuts.** Write them as `Ctrl+S`, `Ctrl+Shift+Z`, `Alt+Delete`, `F5` or `Ctrl+=`. Case and
  order don't matter: `shift+ctrl+s` is `Ctrl+Shift+S`. The bar shows them as ⌃⇧S, and typing
  the shortcut is the same as choosing the item.
- **Only these attributes.** The parts of the menus take no layout attributes (`width`,
  `margin`…). Putting one is an error, because a menu is not in the window.

In the code, an item is like a button:

```rust
impl App for MyApp {
    fn ui(&mut self, ui: &mut Ui) {
        self.screen.show(ui);
        if self.screen.clicked("save") { /* the item, or Ctrl+S */ }
        let toolbar = self.screen.checked("toolbar");
    }
    // The menus of the screen, for the bar of Glove (sent again only when they change).
    fn menus(&self) -> Vec<Menu> { self.screen.menus() }
}
```

`set("save", "enabled", "no")` greys an item out, and `set("recent-1", "visible", "no")` hides it.
The bar follows on the next frame.

### The rules of the menus

Two kinds of rules keep the bar from coming out wrong:

**The file does not load** when a part is out of its place. That means:
- `<menubar>` outside `<screen>`, or a second `<menubar>`;
- `<item>` outside a `<menu>`;
- anything other than `<menu>` in `<menubar>`;
- anything other than `<item>`, `<menu>` and `<separator/>` in a `<menu>`;
- a layout attribute on a part of the menus.

**The designer warns, and the app shows the menus without the fault:**

| Warning | What the app does |
|---|---|
| A menu with nothing to choose | Not shown (Glove does not show an empty menu) |
| A separator at the start or end of a menu, or after another one (also after hidden items) | Not shown |
| A menu without a title, an item without a text | The menu is not shown; the row stays empty |
| An item without an id | Still chosen, but the code cannot tell which (`clicked` needs the id) |
| The same shortcut on two items | Only the first answers |
| Not a shortcut (`Ctrl+Banana`) | No shortcut |
| A shortcut with Super | No shortcut (Super belongs to the keys of Glove) |
| A key that writes, alone or with Shift (`S`, `Shift+A`, `Enter`) | Kept, but it is taken from the text fields: add Ctrl or Alt |
| A submenu inside a submenu | Shown, but hard to reach with the mouse |
| Two menus of the bar, or two items of a menu, with the same name | Shown; nobody knows which is which |
| A title over 20 letters, a text over 40 | Shown; it widens the menu or crowds the bar |
| More than 8 menus in the bar | Shown; they don't fit on a small screen |
| A second menu with the same `role` | Only the first appears |
| `role` on a submenu | Ignored (it is for the menus of the bar) |
| A menu called Window without `role="window"` | Glove already has Window: use the role |

`menu_problems()` returns these warnings, each with its node.

## 11c. Style: `<style>` and `class`

Without a style, a screen has the look of glove-ui: the theme of Glove draws every component,
and the screen changes with the theme. An app with a look of its own (a calculator, a player, a
game) writes it in a style file, a small CSS, beside its screens. The screen says where the
things are; the style says how they look. A rule changes only what it says: a component no rule
touches keeps the look of glove-ui.

```
my-app/
  screens/main.gform
  styles/main.css
```

```xml
<screen title="Calculator" width="300" height="500" padding="0">
  <style src="../styles/main.css"/>
  <constraints width="fill" height="fill">
    <label id="display" text="0" … />
    <button id="d7" text="7" class="digit" … />
    <button id="add" text="+" class="op" … />
  </constraints>
</screen>
```

```css
/* styles/main.css: the body and the number. */
screen      { background: #1c1d20; }
#display    { font-size: 52; color: #f4f4f6; text-align: end; }
/* The keys: round, and the operations in the accent of the theme. */
button      { font-size: 22; border-radius: 50%; }
.digit      { background: #3a3b40; color: #f4f4f6; }
.digit:hover  { background: #47484e; }
.digit:active { background: #5c5d64; }
.op         { background: theme.accent; color: #ffffff; }
.op.lit     { background: #ffffff; color: theme.accent; }
```

**`<style>`.** It goes right inside `<screen>` and is not drawn. `src` is the file, from the
folder of the screen. A screen may have several: they add up in their order (a later file wins
at the same weight), so a `common.css` of the app and a file of each screen work together. A
`<style>` without `src` takes the CSS as its text, for a rule or two:
`<style>.op { color: red; }</style>`.

**Where the file is found.** `Form::load(path)` reads the `src` from the folder of the screen,
and so do the designer of Glove Forms and Glove Code (and they draw the screen again when the
style file changes, in the editor or outside). `Form::parse_in(text, dir)` does the same for a
text whose folder is known. An installed program, which carries its screens inside, gives the
files too:

```rust
Form::parse_with(
    include_str!("../screens/main.gform"),
    &[("../styles/main.css", include_str!("../styles/main.css"))],
)
```

The name is the `src` as the screen writes it. `form.style_files()` lists the files read.

**Selectors.** A tag (`button`), one or more classes (`.op`, `.op.lit`), an id (`#display`),
or all of them together (`button.op.lit`); `*` is any component. One state may follow:
`:hover` (the mouse over it), `:active` (pressed), `:disabled` (`enabled="no"`). Several
selectors share a rule with commas (`.digit, .fn { … }`). There are no descendants
(`panel button`): give the component a class.

**Which rule wins.** All the rules that match a component add up. When two set the same
property, the more specific one wins: an id counts 100, each class or state 10, the tag 1. At
the same weight, the later one in the file wins. A state takes the rules of the normal state and,
over them, its own: `.digit:hover` needs to say only what changes.

**Properties.**

| Property | Value | On |
|---|---|---|
| `background` | a color; `transparent`; on `screen`, also `metal` (the brushed metal of the classic looks) | screen, label, button |
| `color` | a color: the letters | label, button |
| `font-size` | points (`22` or `22px`) | label, button |
| `font-weight` | `bold`, `normal`, or a number (600 or more is bold) | label, button |
| `text-align` | `start`, `center`, `end` (`left`, `right` too) | label |
| `border-radius` | points, or a percent of the smaller side (`50%`: a circle, or a pill on a wide button) | label, button |
| `border` | the width and the color (`1 #dfe0e4`), or `none` | label, button |
| `appearance` | `key`: the gel key of the classic calculators (the class `lit` lights it); `lcd`: their liquid crystal display | button; label |

The colors are `#rgb`, `#rrggbb`, `#rrggbbaa`, `white`, `black`, `transparent`, or a color of
the theme (`theme.accent`, `theme.text`, …, as in §11). The colors of a style are drawn as they
are: the dark looks do not change them. A screen with a style for one look of Glove is made for
that look; an app with several looks has a screen for each (the Calculator has
`classic.gform`, `modern-light.gform` and `modern-dark.gform`) and the code picks the one of
`ui.theme` (`modern`, `dark`).

A styled label or button takes the size the layout gives it (in `<constraints>`, its `width`
and `height`). A text wider than it gets smaller until it fits. A label with a `background`
gets 10 points of space inside, at the start and at the end.

**In the code.** `class` is an attribute like the others: `form.set("add", "class", "op lit")`
lights the key. Change it only when it changes: every `set` lays the screen out again.

**Errors.** A property the style does not know, a `{` without its `}`, a selector with a
descendant or an unknown state is an error of the screen. With a file, the message starts
with its name and line (`../styles/main.css:4: unknown property "colour"`) and the error is at
the line of its `<style>`; a missing file is an error too. A `<style src>` stays empty: its CSS
is in the file. `<style>` goes right inside `<screen>`.

## 11d. The values of an attribute

`glove_ui::form::choices(tag, attr)` says the values an attribute takes:

- `Choices::Closed`: only these. Examples: `yes`/`no`; `visible` (`yes`, `invisible`, `gone`);
  `resize`; `chain-h`/`chain-v`; `orientation`; `direction`; `side`; the `role` of a menu.
- `Choices::Open`: these or another typed. Examples: `width`/`height` (`wrap`, `fill`, `match`,
  `50%`, or a number); `color` (the colors of the theme, or `#rrggbb`); `gravity`/`align`.
- `None`: free text or a number (a title, an id, a margin).

The designer shows a closed attribute as a list to choose from, so no value can be mistyped. In
that list, "—" means not written, the default. An open attribute is a field with a ▾ list of its
values beside it. The completion of Glove Code offers the same values.

## 11e. A screen that works with no code

A screen can do what it is for by itself: its components read each other (**bindings**), and
buttons and menu items do things (**actions**). The code is left for what only code does
(install a font, run a command).

**Bindings.** An attribute that starts with `@` takes the value of another component, at each
frame; `{@…}` inside a text puts the value there.

| Written | The value |
|---|---|
| `@id` | the item chosen of a list, dropdown, radio or segmented (its value: after `=` in `items`, or the `value` of the `<segment>`), the text of a field, the character of a `<charmap>`, `yes`/`no` of a checkbox |
| `@id.index`, `@id.text` | the position of the item chosen, its label |
| `@id.count` | how many items (the characters of a `<charmap>`) |
| `@id.code` | the code of the first character: `U+0041` |
| `@id.copied` | `yes` when the character of the `<charmap>` was copied |
| `@id=v`, `@id!=v` | `yes`/`no`: the value (or the position) is `v` |

`visible`, `enabled` and `checked` take them as yes/no (`visible="@modes=1"` shows the
component while the second segment is chosen; a menu item `checked="@modes=1"` has the mark).

**Items with values.** `items="Greek=U+0391-U+03C9|Arrows=U+2190-U+21FF"`: the list shows the
label, the binding gives the value. `value="DejaVu Sans"` chooses the item with that value (or
label) when the screen opens.

**Actions.** A `<button>` or a menu `<item>` with `action`:

| `action` | Does |
|---|---|
| `copy` | copies the value of the `target` (ids: the first one shown that has a value) |
| `clear` | empties the `target` field (or the choice of a list, of a `<charmap>`) |
| `select` | chooses in the `target` the item whose value, label or position is `value` |
| `type` | types `value` at the end of the `target` field |
| `close` | closes the window |
| `screenshot` | takes a picture and closes the window: `what` (`area` to drag, `window` to click, `screen`), `delay` (seconds), `open` (`yes`: in the Viewer, to draw on it); each one a binding too (`what="@what"`). Glove saves it in Pictures and copies it |

**Sources.** `source="fonts"` fills a list or dropdown with the font families installed (read
in a thread). `refresh(id, Some("Family"))` reads it again and chooses one.

**The components of characters.**

- `<charmap>`: the characters of `range` in cells to choose (a click chooses, a double click
  copies; `copy="no"`: it does not). `range`: `U+0021-U+007E`, `0x391-0x3C9`, `A-Z`, several
  with commas, or a binding (`range="@blocks"`); empty, with a `font`: every character of the
  font. `font`: a family (`font="@fonts"`), empty: the font of the interface.
- `<glyph>`: one character big (`text="@map"`), in its `font`; `lines="yes"` draws the lines of
  the font: ascent, capitals, x height, baseline and descent.
- `<keyboard>`: the keyboard on the screen in the layout of Glove (`layout="auto"`) or `br`/
  `us`, with Shift, space and erase; a key clicked types into the `target` field, and a key
  typed on the real keyboard lights.
- `<clock>`: the analog face with the time now (white in any theme, as a real clock; the
  hand of the seconds with `seconds="yes"`, the numbers with `numbers="yes"`). It gives the
  time to the bindings: `@id` (`14:05:09`), `@id.short` (`14:05`), `@id.date` (the date in
  full, in the language of Glove), `@id.hour`, `@id.minute`, `@id.second`; the screen wakes
  at the turn of each second.

```xml
<list id="blocks" items="Basic Latin=U+0021-U+007E|Greek=U+0391-U+03C9" selected="0" …/>
<charmap id="map" range="@blocks" …/>
<glyph id="big" text="@map" …/>
<label id="code" text="@map.code" …/>
<button id="copy" text="Copy" action="copy" target="map" enabled="@map" …/>
```

## 12. The API (`glove_ui::form::Form`)

| Call | Does |
|---|---|
| `Form::load(path)`, `Form::parse(text)` | Reads a screen. Errors say the line and the column. |
| `show(ui)` | Draws it (each frame). |
| `clicked(id)`, `changed(id)`, `events()` | What happened this frame. |
| `text(id)`, `checked(id)`, `value(id)`, `selected(id)` | What the user typed or chose. |
| `set(id, attr, value)` | Changes any attribute while running, for example `set("save", "enabled", "no")` or `set("status", "text", "Saved")`. Portuguese names work here too. |
| `set_text(id, text)` | Sets the text of a label or a button, or the value of a field. |
| `set_output(id, text)` | The text of an `<output>` (without laying the screen out again). |
| `set_image(id, bytes)` | The picture of an `<image>` (PNG, JPEG…). |
| `value_of("id.code")` | The value of a binding (11e). |
| `select_value(id, v)` | Chooses the item whose value, label or position is `v`. |
| `refresh(id, select)` | Reads the `source` of a list again. |
| `window()` | The size, minimum and resizable flag the `<screen>` asks for. |
| `set_rtl(true)` | Lays the screen out right to left. |
| `build_problems()`, `layout_problems()` | What the engine could not understand: an unknown id, a bad value, a circle of rules. |
| `menus()` | The menus of the `<menubar>` for `App::menus`, without hidden parts or visual faults. |
| `choose(id)` | Chooses a menu item from the code, as the bar would (a click, and the mark changes). |
| `menu_problems()` | The warnings of the menus (see 11b). |
| `glove_ui::form::normalize_shortcut(s)` | A shortcut in the form the keys of Glove use (`"ctrl+="` → `"Ctrl+equal"`), or `None`. |

## 13. Errors

- **Reading errors stop the load.** These are an unknown tag, an attribute a tag doesn't have,
  an id used twice, or loose text inside a tag. The error gives the line and the column, and
  Glove Code underlines the place.
- **Rule problems don't stop anything.** These are an anchor to an id that doesn't exist, a
  wrong value, a component without anchors, or a circle of rules. The screen is still drawn,
  and the designer lists the problems with a **Fix** button.

## 14. Portuguese aliases (old files)

| Portuguese | English |
|---|---|
| `tela`, `restricoes`, `coluna`, `linha`, `grade`, `camadas`, `painel`, `rolagem`, `abas`, `aba` | `screen`, `constraints`, `column`, `row`, `grid`, `stack`, `panel`, `scroll`, `tabs`, `tab` |
| `guia`, `barreira`, `grupo`, `fluxo` | `guide`, `barrier`, `group`, `flow` |
| `titulo`, `rotulo`, `pequeno`, `paragrafo`, `botao`, `campo`, `senha`, `busca`, `texto`, `caixa`, `opcoes`, `menu`, `deslizante`, `lista`, `progresso`, `separador`, `espaco` | `title`, `label`, `small`, `paragraph`, `button`, `field`, `password`, `search`, `textarea`, `checkbox`, `radio`, `dropdown`, `slider`, `list`, `progress`, `separator`, `spacer` |
| `barra-de-menus` (`menu`, `item` and `separador` inside it keep their names) | `menubar` |
| `atalho`, `papel` (values `aplicativo`, `janela`) | `shortcut`, `role` (`app`, `window`) |
| `texto`, `titulo`, `largura`, `altura`, `margem-*`, `recuo-*`, `margem-se-sumir-*`, `visivel`, `ativo`, `dica`, `valor`, `marcado`, `itens`, `selecionado`, `padrao`, `cor`, `negrito`, `tamanho`, `dica-vazia`, `espaco`, `colunas`, `largura-rotulo`, `gravidade`, `alinhar`, `peso`, `vies-h/v`, `cadeia-h/v`, `proporcao`, `circulo`, `raio`, `angulo`, `orientacao`, `pos`, `lado`, `quebra`, `direcao`, `redimensionavel` | `text`, `title`, `width`, `height`, `margin-*`, `padding-*`, `gone-margin-*`, `visible`, `enabled`, `tooltip`, `value`, `checked`, `items`, `selected`, `default`, `color`, `bold`, `size`, `placeholder`, `spacing`, `columns`, `label-width`, `gravity`, `align`, `weight`, `bias-h/v`, `chain-h/v`, `ratio`, `circle`, `radius`, `angle`, `orientation`, `position`, `side`, `wrap`, `direction`, `resizable` |
| sides `topo`, `baixo`, `inicio`, `fim`, `esquerda`, `direita`, `base`; target `pai` | `top`, `bottom`, `start`, `end`, `left`, `right`, `baseline`; `parent` |
| values `conteudo`, `preencher`, `restricao`, `sim`, `nao`, `invisivel`, `some`, `espalhada`, `dentro`, `agrupada`, `centro`, `esticar` | `wrap`, `fill`, `match`, `yes`, `no`, `invisible`, `gone`, `spread`, `spread-inside`, `packed`, `center`, `stretch` |

The table in code is `glove_layout::vocab`. One exception: on `<tela>` and `<painel>` the old
`margem` was their **padding**, and it is read as `padding`. In English, `margin` is always the
space outside a component.
