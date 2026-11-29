# Why the Pen reference has a short toolbar

The screenshot's rail shows Move, Hand, Comment, Variables and Find,
followed by the palette on its own. This fits the read-only branch of the
installed Pen 1.2.27 toolbar. Merely activating Comment is not that switch.

## Read-only evidence

- Inspected `/Applications/Pen.app/Contents/Resources/app.asar` without
  starting or changing Pen or reading any opened design. SHA-256
  `bd2358de18503aeced02246c3e586f4162c692de0861938ee923748c4d14189f`.
- REA retained the limited archive inspection as
  `ev_63ab69f9b2f9b77c13d191a0d9ec6ce7dc4ea1d1b53fe9b4eb7e6ea364ce8f35`.
  Its per-source analysis did not complete the large minified renderer.
  The archive also had integrity contradictions in unpacked dependencies.
  No conclusion here depends on those dependencies or on the full graph.
- A bounded read of the packed `out/editor/assets/index.js` verified its
  ASAR member SHA-256
  `78a6db99580bad6c2eade66b92ec2911e68854747ad347c521a866a843bcb0c6`.
  In that decoded UTF-16 string, the toolbar call at index 10737893
  passes `scenegraph.isReadonly` to the toolbar. The tool table around
  10052688 marks only Move, Hand and Comment as available in that state.
  The grouping and filter at 10056890–10058980 remove drawing groups
  and their menus when none of the group's tools is allowed. Variables
  and Find are appended outside that filter around 10058980–10060670.

The evidence explains the layout, not why the active reference file was
read-only. We have not manipulated that document or observed a runtime
change of its access. Mirror the shortened rail in an actual viewer
state. Hiding drawing tools whenever an editor opens Comments would
misrepresent the reference and reduce ordinary editing capability.
