# Layout documents as the Herdr app writes them

Each file is a `herdr-app` document. The app has no published format, so
these are made by hand from the types the app serializes
(`src/mirror.rs`, `src/layout.rs` and `src/model.rs` of
github.com/herdrdev/herdr-app). The document has had one shape from the
app's first release to v0.1.21.

- `app-0.1.21-single.json`: a fresh window. One space, one tab, one pane.
- `app-0.1.21-splits.json`: two spaces, named and unnamed tabs, splits to
  the right and down with the weights the app gives them, and a border
  someone dragged.
- `app-0.1.21-panes.json`: everything else a tab's node can carry: a mod
  pane with props, a size in pixels, a hidden node, a title, a stack with
  its shown child and header, and a floating block.
- `app-omitted.json`: the fields the app accepts as left out.
- `app-next-floating.json`: keys a newer app adds to a space and a tab,
  taken from the app's own test of unknown fields.
- `koalaty.json`: a document koalaty wrote into, with what it keeps on a space.

`src/shared/fixture_tests.rs` reads them.
