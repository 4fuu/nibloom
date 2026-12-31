cask "nibloom" do
  version "2027.101.0"
  sha256 "d9ed2921d5c59502728d45b60ec5ce22904c45b17003217899a9316b1423e3a8"

  auto_updates true
  url "https://github.com/4fuu/nibloom/releases/download/v#{version}/nibloom-v#{version}-macos-arm64.zip"
  name "Nibloom"
  desc "Desktop code editor built on Native Shell"
  homepage "https://github.com/4fuu/nibloom"

  depends_on arch: :arm64

  app "Nibloom.app"
  binary "#{appdir}/Nibloom.app/Contents/MacOS/nibloom"
end
