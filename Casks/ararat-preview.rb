cask "ararat-preview" do
  version :latest
  sha256 :no_check

  url "https://github.com/YosukeIida/ararat/releases/download/update-feed/Ararat-Preview.zip"
  name "Ararat Preview"
  desc "Chromium browser with Arc's workflow and vertical tabs"
  homepage "https://github.com/YosukeIida/ararat"

  depends_on arch: :arm64
  depends_on macos: :sequoia

  app "Ararat Preview.app"
end
