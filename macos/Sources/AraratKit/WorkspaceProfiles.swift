extension WorkspaceSnapshot {
    public func profileDisplayName(_ directory: String) -> String {
        profiles.first { $0.directory == directory }?.name ?? directory
    }
}
