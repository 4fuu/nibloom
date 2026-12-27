cask "nibloom" do
  version "2026.1228.0"
  sha256 "985e05e8eaee29662d01924d3b18d7f23c54214eb82924113070f653606858d0"

  auto_updates true
  url "https://github.com/4fuu/nibloom/releases/download/v#{version}/nibloom-v#{version}-macos-arm64.zip"
  name "Nibloom"
  desc "Desktop code editor built on Native Shell"
  homepage "https://github.com/4fuu/nibloom"

  depends_on arch: :arm64

  app "Nibloom.app"
  binary "#{appdir}/Nibloom.app/Contents/MacOS/nibloom"
end
