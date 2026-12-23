cask "nibloom" do
  version "2026.1223.0"
  sha256 "e1970b759f549864e18242e9c155f21d7748cbd6edc0baf6339d2cbcdcb02343"

  auto_updates true
  url "https://github.com/4fuu/nibloom/releases/download/v#{version}/nibloom-v#{version}-macos-arm64.zip"
  name "Nibloom"
  desc "Desktop code editor built on Native Shell"
  homepage "https://github.com/4fuu/nibloom"

  depends_on arch: :arm64

  app "Nibloom.app"
  binary "#{appdir}/Nibloom.app/Contents/MacOS/nibloom"
end
