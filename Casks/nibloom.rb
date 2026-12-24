cask "nibloom" do
  version "2026.1224.1"
  sha256 "47761154463fb361e5b049880c709d46f7547968cee000ec8c6fced1d99f2e59"

  auto_updates true
  url "https://github.com/4fuu/nibloom/releases/download/v#{version}/nibloom-v#{version}-macos-arm64.zip"
  name "Nibloom"
  desc "Desktop code editor built on Native Shell"
  homepage "https://github.com/4fuu/nibloom"

  depends_on arch: :arm64

  app "Nibloom.app"
  binary "#{appdir}/Nibloom.app/Contents/MacOS/nibloom"
end
