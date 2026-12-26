extension WorkspaceSnapshot {
    package var profileDirectories: [String] {
        (profiles + deletedElsewhere).map(\.directory)
    }

    public func profileDisplayName(_ directory: String) -> String {
        profiles.first { $0.directory == directory }?.name ?? directory
    }
}
