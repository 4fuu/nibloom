cask "nibloom" do
  version "2026.1221.0"
  sha256 "74e00813a2037a8e57f8af2642a76af8a798c097626e7c4377107a91f97e0617"

  auto_updates true
  url "https://github.com/4fuu/nibloom/releases/download/v#{version}/nibloom-v#{version}-macos-arm64.zip"
  name "Nibloom"
  desc "Desktop code editor built on Native Shell"
  homepage "https://github.com/4fuu/nibloom"

  depends_on arch: :arm64

  app "Nibloom.app"
  binary "#{appdir}/Nibloom.app/Contents/MacOS/nibloom"
end
