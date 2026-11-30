# R277 native Browser chrome

The macOS sidebar uses a 36 pt AppKit strip and a native, scrollable start surface. Present still uses its separate toolbar. The toolbar guide was the supplied crop and the measured behavior in [the R275 reference](../r275-browser-parity/reference-static.md). The UI uses new native vector paths and system text, without any reference assets or saved URLs.

| Browser width (pt) | Dedicated Back / Forward / Reload | Address pill (x, width in pt) | Import |
| --- | --- | --- | --- |
| 360 | In More | 40, 125 | Icon |
| 480 | In strip and More | 132, 153 | Icon |
| 560 | In strip and More | 132, 183 | Icon and label |
| 1280 | In strip and More | 132, 903 | Icon and label |

The history and device buttons are inside the pill and have their own hit bounds. The compact pill at 474 pt measures 147 pt wide. Split controls use the actual width given by the host. The host calls `Toolbar::set_sidebar_expanded(expanded)` when laying out the same sidebar session, so a narrow expanded window still shows Restore Browser split.

## Integrated macOS replay

Use a fresh scratch design, isolated app profile, and the generated [R275 loopback fixture](../r275-browser-parity/session-fixture.py). Do not use the user's Browser profile. Record screenshots and fixture receipts in the build-owner worktree.

1. Open Browser with no selection and verify the globe, import intro, Enter a URL button, three descriptions and Suggested. The fixture should show no page request until an address is submitted. Resize shorter and confirm the descriptions and bottom section scroll. The button and Cmd-L should both select the real address field. Check that tab navigation and accessibility identify the controls by action, not by artwork.
2. At each table width, check for collisions and confirm the label breakpoints, hover, disabled Back/Forward/Reload before visiting and active browser commands after visiting. Select Phone, Tablet and Desktop in order. Observe the generated page viewport as well as the toolbar's icon and tooltip. Verify that Page Zoom in More acts on the Browser preview and never changes canvas zoom.
3. Open the fixture, follow **Second address**, type a disposable draft, increment the page counter and scroll. Inspect Session History and exercise Back, Forward, one menu jump and Reload. Check the address against the actual page and requests. Use More → Show Start Page to check Recent, then More → Show Current Page. The draft, counter, scroll position and number of loads should be unchanged during that round trip.
4. Check that the slow fixture shows loading, a failed loopback connection shows a failure, and an unsupported address produces inline feedback. A corrected URL or Reload should recover. Test blank, loading and failure separately from the active page and the picker/capture notices.
5. Pick the editable sample on live content, check the active picker appearance and try both editable Import and the single-click selected-element screenshot. Clear the pick to verify the screenshot menu offers Full Page and Visible Area. Check the actual canvas nodes or screenshots. Exercise expand, restore and close split while browsing, then repeat the existing Present and Present-to-sidebar paths.

## Worker verification

Three standalone `rustc` geometry tests passed. They assert measured compact anchors, the label and navigation breakpoints, and disjoint hit ranges including the address accessories at 270, 359, 360, 399, 400, 480, 559, 560 and 1280 pt. Native window pixels, VoiceOver, live navigation and capture are covered by the integration replay above, not claimed by the geometry tests. No Cargo build or preview server operation was performed in this worktree.

A metadata-only `rustc` probe also type-checked the changed native modules against the pinned Objective-C bindings with the added features. The probe used test declarations for the coordinator's expand action and submitted-address seam. It did not link or launch the desktop executable or validate address normalization.
