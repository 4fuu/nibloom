cask "nibloom" do
  version "2026.1219.0"
  sha256 "3e86db6f568dacfb29820b118cc4c3c53291f53824ed17400ac449f5290efae7"

  url "https://github.com/4fuu/nibloom/releases/download/v#{version}/winc-nsh-v#{version}-macos-arm64.zip"
  name "Nibloom"
  desc "Desktop code editor built on Native Shell"
  homepage "https://github.com/4fuu/nibloom"

  depends_on arch: :arm64

  app "Winc.app", target: "Nibloom.app"
  binary "#{appdir}/Nibloom.app/Contents/MacOS/winc-nsh", target: "nibloom"
end
