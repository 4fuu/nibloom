cask "nibloom" do
  version "2026.1220.0"
  sha256 "bd427da2aea1697a7b6916e3283c665a39428d5ba43218bffd306d185ebfad3b"

  url "https://github.com/4fuu/nibloom/releases/download/v#{version}/nibloom-v#{version}-macos-arm64.zip"
  name "Nibloom"
  desc "Desktop code editor built on Native Shell"
  homepage "https://github.com/4fuu/nibloom"

  depends_on arch: :arm64

  app "Nibloom.app"
  binary "#{appdir}/Nibloom.app/Contents/MacOS/nibloom"
end
