# Sidebar layout decisions

The [decision log](spec.md) resolves all screen questions. Compare [layout measurements](../../docs/research/arc-sidebar-layout.md), [the parity ledger](../../docs/mock-parity.md) and the Swift files under `macos/Sources/AraratUI`.

| Decision | Evidence and alternative | View |
|---|---|---|
| SQ-1, SQ-2 | SidebarState starts at 173 pt. SidebarHeaderView starts buttons at x=80 on a square panel, so keep 4 pt corners. U20 uses 6 pt. | [Header](mock/index.html#Header) |
| SQ-3 | Four 47 pt tiles plus five 8 pt gaps need 228 pt. The approved mock uses two columns below 228 pt and four from 228 pt up. It assumes empty slots retain their width. In the current app, `SidebarDragMetrics.favoriteColumns` caps the column count at the number of favourites. From 173 pt up to but excluding 228 pt, three or more favourites fill three columns. One favourite fills the inner width. At 240 pt, three favourites still fill three columns. | [Three](mock/index.html#Three) |
| SQ-4, SQ-5, SQ-6, SQ-7, SQ-16 | An empty grid leaves 8 pt. The host identifies the open tile, so keep 8% fill throughout. Use an initial on tiles and a globe on rows. Select one row. Closing preserves a favourite, removal deletes it. | [Tiles](mock/index.html#Tiles) |
| SQ-9, SQ-10, SQ-11, SQ-12, SQ-13, SQ-14 | Keep ⌘T independent of + and leave Clear unbound. Dense docks keep the active glyph in a 24 pt fill between 32 pt buttons. Media stays above. The 16 pt disclosure follows SidebarState over the 14 pt U20 mapping. | [Dock](mock/index.html#Dense) |
| SQ-15 | SidebarView updates on release. Only drag expansion waits 600 ms and animates for 220/140 ms unless Reduce Motion is on. Show endpoints. U20 suggests about 120 ms each way. | [Folder](mock/index.html#Folder) |
