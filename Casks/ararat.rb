cask "ararat" do
  version :latest
  sha256 :no_check

  url "https://github.com/YosukeIida/ararat/releases/download/update-feed/Ararat.zip"
  name "Ararat"
  desc "Chromium browser with Arc's workflow and vertical tabs"
  homepage "https://github.com/YosukeIida/ararat"

  depends_on arch: :arm64
  depends_on macos: :sequoia

  app "Ararat.app"
end
