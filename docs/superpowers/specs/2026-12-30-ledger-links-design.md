# Links in the ledger's text

Approved by the person on Dec 30 (D-91Q6), as sketched there.

## Why

Paths and addresses break up what is read in the ledger. The person wants to
write and read `[the design](docs/links.md)`, see **the design** in its
sentence, and click it.

## What it does

- **Links:** `[words](target)`, bare `http` and `https` addresses, and names of
  files that are there. The first shows only its words. A `⧉` stands behind
  each.
- **A click** opens a file in the person's editor, at its line, and an address
  in their browser. In a session over SSH, and where no browser starts, the
  address is copied instead, and that is said.
- **A click on `⧉`** copies the address, or the file's whole path.
- **With the mouse on a link,** a box right beneath it shows the whole target
  and what a click does. No text moves.
- **`o`** opens a link, and asks which where there are several.
- **Where:** the details of decisions and tickets, options, and threads; in the
  ledger's own view and in foreman's tab. A row of the list shows the words
  alone, since a click there selects. A link in an option is opened, and does
  not answer. The pane in Claude Code gets what its elements allow.
- **Claude is told** in the descriptions of the tools that it may write them.
- What is stored, copied by `y` and given to an agent stays as it was written.

## What is not a link

- Any scheme but `http`, `https` and `file`, an address with something before
  an `@`, and anything in it that is not seen. It is shown as it is written.
- A file outside of the project, also by a link on the disk.
- What stands between backticks, but for an address or a file by itself.

Where the words look like an address and the target is of another host, the
true host stands behind them.

## Approaches

1. **A box beneath the link** (picked): the address is where one looks, and
   covers a line or two for that moment.
2. **The bottom line of the view:** covers nothing, but is easily missed.
3. **No hovering:** less to build; the address shows only by a key.

## How

- `links.rs` takes a text apart into words and links; nothing else reads
  markdown.
- Files are looked for beside the view, once for what is selected, and again
  at the click, since they come and go.
- Wrapping gives ranges of the text, so that a link keeps its place over a
  line's end.
