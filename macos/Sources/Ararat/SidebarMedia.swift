import AraratEngineAPI
import AraratKit

extension Runtime {
    func refreshMediaCard() {
        guard let sidebar, let adapter, let host else { return }
        sidebar.mediaCard.update(adapter.mediaSessions, tabs: host.tabs() as? [any ARTabAPI] ?? [])
    }

    func revealMediaSource(_ source: TabMediaSession) {
        guard let workspace, let adapter, let item = source.item else { return }
        func current() -> Bool {
            adapter.mediaSessions.contains { $0.live == source.live && $0.generation == source.generation && $0.item == item }
        }
        guard current() else { return }
        selectionGeneration += 1
        workspace.cancelPendingSpaceSwitches()
        let generation = selectionGeneration
        workspace.select(id: item) { [weak self] result in
            guard let self, self.selectionGeneration == generation, current() else { return }
            guard case .success(let next) = result else { self.showResult(result); return }
            let matches = next.spaces.filter { ($0.today + $0.pinned + $0.favorites).contains { $0.id == item } }
            guard let space = matches.first(where: { $0.id == next.shownSpaceId }) ?? matches.first else { return }
            if next.shownSpaceId == space.id {
                self.showAndSelect(result, expectedSpace: space.id, selectedItem: item)
                return
            }
            workspace.showSpaceSelectingTab(id: space.id, item: item) { [weak self] result in
                guard let self, self.selectionGeneration == generation, current() else { return }
                self.showAndSelect(result, expectedSpace: space.id, selectedItem: item)
                self.sidebar?.showSpaceWithoutNotification(id: space.id)
            }
        }
    }
}
